#import <AVFoundation/AVFoundation.h>
#import "Callbacks.h"
#include "InputQueue.hpp"
#include "SpeechOnset.hpp"
#include <time.h>
#include <atomic>
#include <memory>

// Ownership and teardown run on the main thread. No Rust, JSON, allocation or
// model work on the audio thread. Notifications coalesce on a dedicated queue.
static dispatch_queue_t delivery;
static dispatch_source_t signalSource;
static std::shared_ptr<InputQueue> current;
// What the realtime thread may touch. Cleared before teardown, which runs after the unit stops.
static std::atomic<InputQueue *> live{nullptr};
static std::atomic<void *> liveSignal{nullptr};

// Only an atomic load and a monotonic clock read on the render thread.
static std::atomic<uint64_t> holdUntil{0}, speakingUntil{0};
static uint64_t nowNS() { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW); }
// A running AudioUnit can stop delivering buffers without a device event.
// Clock successful callbacks, including buffers full of digital silence.
static std::atomic<uint64_t> inputHeartbeat{0};
bool flash_input_stalled(void) {
    const auto last = inputHeartbeat.load(std::memory_order_acquire);
    const auto now = nowNS();
    return last && now > last && now - last >= 2000000000ULL;
}
void flash_playback(double seconds) {
    speakingUntil.store(seconds > 0 ? nowNS() + uint64_t(seconds*1e9) : 0);
    if (seconds <= 0) holdUntil.store(0);
}
bool flash_holding(void) {
    const auto until = holdUntil.load(std::memory_order_relaxed);
    return until && nowNS() < until;
}

void flash_input_close(void) {
    if (!current) return;
    inputHeartbeat.store(0, std::memory_order_release);
    live.store(nullptr, std::memory_order_release);
    liveSignal.store(nullptr, std::memory_order_release);
    current->close();
    dispatch_source_cancel(signalSource);
    dispatch_sync(delivery, ^{});
    signalSource = nil;
    current.reset();
    holdUntil.store(0);
}

// Opens the ring and its delivery queue. Returns false when it could not start.
bool flash_input_open(int32_t rate) {
    flash_input_close();
    if (!delivery)
        delivery = dispatch_queue_create("studio.flash.input",dispatch_queue_attr_make_with_qos_class(
            DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
    auto queue = current = std::make_shared<InputQueue>();
    auto signal = signalSource = dispatch_source_create(DISPATCH_SOURCE_TYPE_DATA_ADD,0,0,delivery);
    auto onset = std::make_shared<SpeechOnset>();
    dispatch_source_set_event_handler(signal, ^{
        queue->drain([rate, onset](const float *pcm, uint32_t n){
            if (!n) { *onset = {}; holdUntil.store(0); }
            for (uint32_t i = 0; i < n; ++i) {
                if (onset->feed(pcm[i], rate)) {
                    const auto now = nowNS();
                    if (now < speakingUntil.load()) holdUntil.store(now + 160000000);
                } else if (onset->takeSustained()) {
                    // 100 ms of voiced input. Leave room for the stop transcript
                    // without extending a cleared hold or stopping any work.
                    auto until = holdUntil.load();
                    if (until > nowNS()) holdUntil.compare_exchange_strong(until, until + 740000000);
                }
            }
            flash_sample(pcm, n, rate);
        });
    });
    dispatch_activate(signal);
    liveSignal.store((__bridge void *)signal, std::memory_order_release);
    inputHeartbeat.store(nowNS(), std::memory_order_release);
    live.store(queue.get(), std::memory_order_release);
    return true;
}

// Called on the realtime audio thread. Lock-free, no allocation.
void flash_input_push(const float *pcm, uint32_t count, uint32_t stride) {
    auto queue = live.load(std::memory_order_acquire);
    auto signal = liveSignal.load(std::memory_order_acquire);
    if (!queue || !signal || !pcm || !count) return;
    if (stride) inputHeartbeat.store(nowNS(), std::memory_order_release);
    queue->push(pcm, count, stride);
    dispatch_source_merge_data((__bridge dispatch_source_t)signal, 1);
}

AVAudioSinkNode *flash_input_create(int32_t rate) {
    if (!flash_input_open(rate)) return nil;
    auto queue = current;
    auto signal = signalSource;
    return [[AVAudioSinkNode alloc] initWithReceiverBlock:^OSStatus(
            const AudioTimeStamp *, AVAudioFrameCount count, const AudioBufferList *input) {
        if (!input || !input->mNumberBuffers || !count) return noErr;
        const auto &buffer = input->mBuffers[0];
        if (uint64_t(count)*buffer.mNumberChannels*sizeof(float) > buffer.mDataByteSize) {
            return noErr;
        }
        queue->push(static_cast<const float *>(buffer.mData),count,buffer.mNumberChannels);
        dispatch_source_merge_data(signal,1);
        return noErr;
    }];
}
