#pragma once
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#ifdef __OBJC__
@class AVAudioSinkNode;
#endif
#ifdef __cplusplus
extern "C" {
#endif
#ifdef __OBJC__
AVAudioSinkNode *flash_input_create(int32_t rate);
#endif
void flash_playback(double seconds);
bool flash_holding(void);
void flash_input_close(void);
bool flash_input_stalled(void);
bool flash_input_open(int32_t rate);
void flash_input_push(const float *pcm, uint32_t count, uint32_t stride);
void flash_stop(void);
void flash_cancel(int64_t id);
void flash_open(void);
void flash_sample(const float *data, intptr_t length, int32_t rate);
void flash_sound(const float *data, intptr_t length, int32_t rate);
void flash_toggle(void);
void flash_mic_allowed(void);
void flash_mic_rebuilt(bool live, bool echo);
void flash_close(void);
void flash_answer(int64_t grant, int32_t allow);
#ifdef __cplusplus
}
#endif
