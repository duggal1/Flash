#import <AVFoundation/AVFoundation.h>
#import "Callbacks.h"
#include "InputQueue.hpp"
#include <memory>

// Ownership and teardown run on the main thread. No Rust, JSON, allocation or
// model work on the audio thread. Notifications coalesce on a dedicated queue.
static dispatch_queue_t delivery;
static dispatch_source_t signalSource;
static std::shared_ptr<InputQueue> current;

void flash_input_close(void) {
    if (!current) return;
    current->close();
    dispatch_source_cancel(signalSource);
    dispatch_sync(delivery, ^{});
    signalSource = nil;
    current.reset();
}

AVAudioSinkNode *flash_input_create(int32_t rate) {
    flash_input_close();
    if (!delivery)
        delivery = dispatch_queue_create("studio.flash.input",dispatch_queue_attr_make_with_qos_class(
            DISPATCH_QUEUE_SERIAL, QOS_CLASS_USER_INTERACTIVE, 0));
    auto queue = current = std::make_shared<InputQueue>();
    auto signal = signalSource = dispatch_source_create(DISPATCH_SOURCE_TYPE_DATA_ADD,0,0,delivery);
    dispatch_source_set_event_handler(signal, ^{
        queue->drain([rate](const float *pcm, uint32_t n){ flash_sample(pcm,n,rate); });
    });
    dispatch_activate(signal);
    return [[AVAudioSinkNode alloc] initWithReceiverBlock:^OSStatus(
            const AudioTimeStamp *, AVAudioFrameCount count, const AudioBufferList *input) {
        if (!input || !input->mNumberBuffers || !count) return noErr;
        const auto &buffer = input->mBuffers[0];
        if (uint64_t(count)*buffer.mNumberChannels*sizeof(float) > buffer.mDataByteSize) {
            queue->close();
            return noErr;
        }
        if (queue->push(static_cast<const float *>(buffer.mData),count,buffer.mNumberChannels))
            dispatch_source_merge_data(signal,1);
        return noErr;
    }];
}
