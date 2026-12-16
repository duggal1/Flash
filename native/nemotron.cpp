// One GPU context, one stream and one owning thread per helper process.
// EOF destroys the decoder before the Metal library tears down global state.
#include <array>
#include <unistd.h>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <memory>
#include <nemo_speech/asr.h>
struct NemoEar {
  nemo_speech_asr_recognizer *decoder = nullptr;
  nemo_speech_asr_stream *stream = nullptr;
  ~NemoEar() {
    if (stream)
      nemo_speech_asr_stream_close(stream);
    if (decoder)
      nemo_speech_asr_destroy(decoder);
  }
};
static NemoEar *nemo_new(const char *path, int gpu) {
  nemo_speech_asr_model_config m{sizeof(m), path, nullptr};
  nemo_speech_asr_backend_config b{sizeof(b), gpu};
  nemo_speech_asr_streaming_config s{sizeof(s), 0.16f, 0, 0, 1};
  nemo_speech_asr_recognizer_config c{};
  c.size = sizeof(c);
  c.model = &m;
  c.backend = &b;
  c.streaming = &s;
  auto ear = std::make_unique<NemoEar>();
  if (nemo_speech_asr_create(&c, &ear->decoder) != NEMO_SPEECH_ASR_OK) {
    fprintf(stderr, "ASR load: %s\n", nemo_speech_asr_last_error());
    return nullptr;
  }
  return ear.release();
}

static int nemo_push(NemoEar *e, const float *pcm, size_t n, int rate, bool end,
                        char *out, size_t cap) {
  if (!e->stream) {
    auto opts = nemo_speech_asr_recognition_options_default();
    opts.language_code = "en-US";
    opts.interim_results = true;
    if (nemo_speech_asr_streaming_recognize(e->decoder, &opts, &e->stream))
      return -1;
  }
  if (n && nemo_speech_asr_stream_push_f32(e->stream, pcm, n, rate))
    return -2;
  if (end && nemo_speech_asr_stream_finish(e->stream))
    return -3;
  int state = 0;
  while (true) {
    nemo_speech_asr_result *r = nullptr;
    if (nemo_speech_asr_stream_next(e->stream, &r))
      return -4;
    if (!r)
      break;
    if (nemo_speech_asr_result_alternative_count(r)) {
      const char *t = nemo_speech_asr_result_transcript(r, 0);
      if (t && *t) {
        if (strlen(t) >= cap) {
          nemo_speech_asr_result_destroy(r);
          return -5;
        }
        memcpy(out, t, strlen(t) + 1);
        state = nemo_speech_asr_result_is_final(r) ? 2 : 1;
      }
    }
    nemo_speech_asr_result_destroy(r);
  }
  if (end) {
    nemo_speech_asr_stream_close(e->stream);
    e->stream = nullptr;
  }
  // Never promote an interim hypothesis to a command on flush.
  return end && state != 2 ? 0 : state;
}
static bool nemo_reset(NemoEar *e) {
  if (e->stream) {
    nemo_speech_asr_stream_close(e->stream);
    e->stream = nullptr;
  }
  return true;
}

#include "decoder.hpp"

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  alarm(90);
  std::unique_ptr<NemoEar> ear(nemo_new(argv[1], 0));
  if (!ear) return 3;
  return serve(ear.get(), nemo_reset, nemo_push);
}
