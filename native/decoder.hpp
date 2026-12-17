#pragma once
#include <unistd.h>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
// Local, native-endian frames. [sample count, rate, finish] + float PCM.
// Each response is a signed byte count followed by bounded UTF-8 text.
static bool reply(int32_t size, const char *text = nullptr) {
  return fwrite(&size, sizeof(size), 1, stdout) == 1 &&
         (size <= 0 || fwrite(text, 1, size, stdout) == size_t(size)) &&
         fflush(stdout) == 0;
}

template <typename Ear, typename Reset, typename Push>
int serve(Ear *ear, Reset reset, Push push) {
  if (!reply(0)) return 3;
  alarm(0);
  bool cold = true;
  std::array<float, 32768> pcm;
  char text[8192];
  for (;;) {
    uint32_t header[3];
    size_t got = fread(header, 1, sizeof(header), stdin);
    if (!got && feof(stdin)) return 0;
    if (got != sizeof(header)) return 4;
    auto [n, rate, command] = header;
    // Low bits select push, finish or reset. Lanes are commands, system audio, and confirmation.
    const unsigned lane = command >> 2, op = command & 3;
    if (n > pcm.size() || rate < 8000 || rate > 96000 || lane > 2 || op > 2 ||
        (op == 2 && n) || fread(pcm.data(), sizeof(float), n, stdin) != n)
      return 5;
    alarm(cold ? 90 : 10);
    int state = 0;
    if (op == 2) state = reset(ear, lane) ? 0 : -1;
    else state = push(ear, lane, pcm.data(), n, rate, op == 1, text, sizeof(text));
    alarm(0);
    if (op != 2 && n > 0) cold = false;
    if (!reply(state > 0 ? int32_t(strlen(text)) : state, text)) return 6;
    if (state < 0) return 7;
  }
}
