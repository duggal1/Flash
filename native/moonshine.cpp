#include "decoder.hpp"
#include <moonshine-c-api.h>
#include <string>
#include <pthread/qos.h>

struct Ear {
    int model;
    int streams[2] = {-1, -1};
    ~Ear() {
        for (int stream : streams) if (stream >= 0) moonshine_free_stream(model, stream);
        moonshine_free_transcriber(model);
    }
};

static bool reset(Ear *ear, unsigned lane) {
    int &stream = ear->streams[lane];
    if (stream < 0) return true;
    const auto result = moonshine_free_stream(ear->model, stream);
    stream = -1;
    return result == 0;
}

static int push(Ear *ear, unsigned lane, const float *pcm, int n, int rate, bool end, char *text, size_t capacity) {
    const int model = ear->model;
    int &stream = ear->streams[lane];
    if (stream < 0) {
        if (!n) return 0;
        stream = moonshine_create_stream(model, 0);
        if (stream < 0 || moonshine_start_stream(model, stream)) return -1;
    }
    if (n && moonshine_transcribe_add_audio_to_stream(model, stream, pcm, n, rate, 0)) return -1;
    if (end && moonshine_stop_stream(model, stream)) return -1;
    transcript_t *result = nullptr;
    if (moonshine_transcribe_stream(model, stream, 0, &result)) return -1;
    std::string words;
    for (size_t i = 0; result && i < result->line_count; ++i) {
        const char *line = result->lines[i].text;
        if (!line || !*line) continue;
        if (!words.empty()) words += ' ';
        words += line;
        if (words.size() >= capacity) return -1;
    }
    if (end && !reset(ear, lane)) return -1;
    if (words.empty()) return 0;
    memcpy(text, words.c_str(), words.size() + 1);
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0);
    alarm(90);
    const moonshine_option_t options[] = {
        {"transcription_interval", "0.64"},
        {"decode_incomplete_lines", "true"},
    };
    const int model = moonshine_load_transcriber_from_files(argv[1],
        MOONSHINE_MODEL_ARCH_MEDIUM_STREAMING, options, std::size(options), MOONSHINE_HEADER_VERSION);
    if (model < 0) {
        fprintf(stderr, "Moonshine: %s\n", moonshine_error_to_string(model));
        return 3;
    }
    Ear ear{model};
    return serve(&ear, reset, push);
}
