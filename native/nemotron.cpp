// Nemotron 3.5 ASR Streaming 0.6B. One resident recognizer on Metal, one cache-aware stream per
// utterance. Keep the model warm but isolate decoder history between independent commands.
#include "decoder.hpp"
#include <cstdlib>
#include <memory>
#include <nemo_speech/asr.h>
#include <pthread/qos.h>
#include <string>
#include <vector>

struct Ear {
  nemo_speech_asr_recognizer *model = nullptr;
  nemo_speech_asr_stream *streams[3] = {};
  std::string heard[3];
  int rates[3] = {};
  ~Ear() {
    for (auto *s : streams)
      if (s) nemo_speech_asr_stream_close(s);
    if (model) nemo_speech_asr_destroy(model);
  }
};

static bool reset(Ear *ear, unsigned lane) {
  if (ear->streams[lane]) nemo_speech_asr_stream_close(ear->streams[lane]);
  ear->streams[lane] = nullptr;
  ear->heard[lane].clear();
  ear->rates[lane] = 0;
  return true;
}

static bool open(Ear *ear, unsigned lane, int rate) {
  auto options = nemo_speech_asr_recognition_options_default();
  options.language_code = "en-US";
  // Other S-initial hints delay the first complete "stop" by one encoder step.
  // Bias individual words only on the command channel. Keep spoken digits intact.
  static const char *const control[] = {"stop"};
  static const char *const actions[] = {"Open", "Close", "Type", "Enter", "Write", "Click", "Approve", "Cancel", "Read", "Paste", "Copy"};
  static const char *const digits[] = {"zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"};
  static const char *const greetings[] = {"hello", "hi", "hey", "thanks", "please", "goodbye"};
  static const nemo_speech_asr_speech_context commands[] = {
      {sizeof(commands[0]), control, std::size(control), 2.f},
      {sizeof(commands[0]), actions, std::size(actions), 1.f},
      {sizeof(commands[0]), digits, std::size(digits), 1.f},
      {sizeof(commands[0]), greetings, std::size(greetings), 1.f}};
  if (lane != 1) {
    options.speech_contexts = commands;
    // A pending approval may only bias stop. Never favor a positive answer.
    options.speech_context_count = lane == 2 ? 1 : std::size(commands);
    options.verbatim_transcripts = true;
  }
  options.interim_results = true;
  options.enable_automatic_punctuation = true;
  if (nemo_speech_asr_streaming_recognize(ear->model, &options, &ear->streams[lane]) != NEMO_SPEECH_ASR_OK)
    return false;
  ear->rates[lane] = rate;
  return true;
}

// Returns 1 with the newest hypothesis, 0 for none, negative on failure.
static int push(Ear *ear, unsigned lane, const float *pcm, int n, int rate, bool end, char *text,
                size_t capacity) {
  auto *&stream = ear->streams[lane];
  // The rate is fixed per stream. A new device rate starts a fresh one.
  if (stream && n && ear->rates[lane] != rate) reset(ear, lane);
  if (!stream) {
    if (!n) return 0;
    if (!open(ear, lane, rate)) return -1;
  }
  if (n && nemo_speech_asr_stream_push_f32(stream, pcm, size_t(n), rate) != NEMO_SPEECH_ASR_OK) return -2;
  if (end) {
    if (nemo_speech_asr_stream_finish(stream) != NEMO_SPEECH_ASR_OK) return -3;
  }
  std::string latest;
  bool final = false;
  for (;;) {
    nemo_speech_asr_result *result = nullptr;
    if (nemo_speech_asr_stream_next(stream, &result) != NEMO_SPEECH_ASR_OK) return -4;
    if (!result) break;
    if (nemo_speech_asr_result_alternative_count(result)) {
      const char *words = nemo_speech_asr_result_transcript(result, 0);
      const bool is_final = nemo_speech_asr_result_is_final(result);
      // After a final, an empty interim of the next utterance must not erase it.
      if (words && *words && !(final && !is_final)) latest = words;
      final |= is_final;
    }
    nemo_speech_asr_result_destroy(result);
  }
  auto &heard = ear->heard[lane];
  if (end) {
    if (latest.empty()) latest.swap(heard);
    reset(ear, lane);
  } else if (!latest.empty()) {
    heard = latest;
  }
  if (latest.empty()) return 0;
  if (latest.size() >= capacity) return -5;
  memcpy(text, latest.c_str(), latest.size() + 1);
  return 1;
}

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
  alarm(120);
  std::string path = argv[1];
  constexpr auto model_name = "nemotron-3.5-asr-streaming-0.6b.q8_0.gguf";
  if (!path.ends_with(".gguf")) path += std::string("/") + model_name;
  if (path.substr(path.find_last_of('/') + 1) != model_name) {
    fprintf(stderr, "FlashASR requires Nemotron 3.5 ASR Streaming 0.6B.\n");
    return 2;
  }
  nemo_speech_asr_model_config model{sizeof(model), path.c_str(), nullptr};
  nemo_speech_asr_backend_config backend{sizeof(backend), 0};
  // Request 160 ms chunks. The shipped model reports a 320 ms step with default right context.
  const char *right = getenv("FLASH_NEMO_RIGHT");
  nemo_speech_asr_streaming_config streaming{sizeof(streaming), 0.16f, 0, 0, right ? atoi(right) : -1};
  nemo_speech_asr_recognizer_config config{};
  config.size = sizeof(config);
  config.model = &model;
  config.backend = &backend;
  config.streaming = &streaming;
  auto ear = std::make_unique<Ear>();
  if (nemo_speech_asr_create(&config, &ear->model) != NEMO_SPEECH_ASR_OK) {
    fprintf(stderr, "Nemotron: %s\n", nemo_speech_asr_last_error());
    return 3;
  }
  // Compile every Metal kernel before the first word: one second of near-silence per lane.
  {
    std::vector<float> hum(16000);
    for (size_t i = 0; i < hum.size(); ++i) hum[i] = 1e-4f * float((i * 7919) % 200) / 200.f;
    char scratch[256];
    for (unsigned lane = 0; lane < 2; ++lane) {
      for (size_t at = 0; at < hum.size(); at += 1280)
        if (push(ear.get(), lane, hum.data() + at, 1280, 16000, at + 1280 >= hum.size(), scratch, sizeof scratch) < 0)
          return 3;
    }
  }
  return serve(ear.get(), reset, push);
}
