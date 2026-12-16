#pragma once
#include <algorithm>
#include <array>
#include <atomic>
#include <cstdint>

// One hardware producer, one serial consumer. A gap invalidates the route.
// No partial block or later suffix can pass as a whole command.
class InputQueue {
    static constexpr uint32_t capacity = 32768;
    std::array<float, capacity> pcm{};
    alignas(64) std::atomic<uint32_t> head{0};
    alignas(64) std::atomic<uint32_t> tail{0};
    std::atomic<bool> active{true};
public:
    void close() { active.store(false, std::memory_order_release); }

    bool push(const float *src, uint32_t n, uint32_t stride) {
        if (!active.load(std::memory_order_acquire)) return false;
        auto h = head.load(std::memory_order_relaxed);
        const auto used = h - tail.load(std::memory_order_acquire);
        if (!src || !stride || n > capacity - used) {
            close();
            return false;
        }
        for (uint32_t i = 0; i < n; ++i) pcm[(h+i)%capacity] = src[size_t(i)*stride];
        head.store(h+n, std::memory_order_release);
        return true;
    }

    template<typename Consume> void drain(Consume consume) {
        auto t = tail.load(std::memory_order_relaxed);
        const auto h = head.load(std::memory_order_acquire);
        while (t != h && active.load(std::memory_order_acquire)) {
            const auto n = std::min(h-t,capacity-t%capacity);
            consume(pcm.data()+t%capacity,n);
            t += n;
            tail.store(t, std::memory_order_release);
        }
    }
};
