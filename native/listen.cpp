#include <sherpa-onnx/c-api/c-api.h>
#include <cstring>
#include <memory>
#include <string>
#include <vector>

struct Ear {
    const SherpaOnnxOnlineRecognizer *model = nullptr;
    const SherpaOnnxOnlineStream *stream = nullptr;
    std::string partial;
    ~Ear() {
        if (stream) SherpaOnnxDestroyOnlineStream(stream);
        if (model) SherpaOnnxDestroyOnlineRecognizer(model);
    }
    bool reset() {
        if (stream) SherpaOnnxDestroyOnlineStream(stream);
        partial.clear();
        stream = SherpaOnnxCreateOnlineStream(model);
        return stream;
    }
};

extern "C" Ear *ear_new(const char *path) try {
    auto ear = std::make_unique<Ear>();
    const std::string dir = std::string(path) + "/";
    const std::string suffix = ".int8.onnx";
    const auto enc = dir+"encoder"+suffix, dec = dir+"decoder"+suffix;
    const auto join = dir+"joiner"+suffix, tokens = dir+"tokens.txt";
    SherpaOnnxOnlineRecognizerConfig c{};
    c.feat_config = {16000,80};
    c.model_config.transducer.encoder = enc.c_str();
    c.model_config.transducer.decoder = dec.c_str();
    c.model_config.transducer.joiner = join.c_str();
    c.model_config.tokens = tokens.c_str();
    c.model_config.provider = "cpu";
    c.model_config.num_threads = 2;
    c.decoding_method = "greedy_search";
    ear->model = SherpaOnnxCreateOnlineRecognizer(&c);
    if (!ear->model || !ear->reset()) return nullptr;
    return ear.release();
} catch (...) { return nullptr; }

extern "C" void ear_free(Ear *e) { delete e; }
extern "C" bool ear_reset(Ear *e) try { return e->reset(); } catch (...) { return false; }
extern "C" int ear_push(Ear *e, const float *x, size_t n, int rate, bool end, char *out, size_t cap) try {
    if (!e->stream || rate < 8000 || rate > 96000 || n > INT32_MAX) return -1;
    if (n) SherpaOnnxOnlineStreamAcceptWaveform(e->stream,rate,x,n);
    if (end) {
        // Flush the right context at the source rate before closing this utterance.
        std::vector<float> tail(rate/2);
        SherpaOnnxOnlineStreamAcceptWaveform(e->stream,rate,tail.data(),tail.size());
        SherpaOnnxOnlineStreamInputFinished(e->stream);
    }
    bool decoded = false;
    while (SherpaOnnxIsOnlineStreamReady(e->model,e->stream)) {
        SherpaOnnxDecodeOnlineStream(e->model,e->stream);
        decoded = true;
    }
    if (!end && !decoded) return 0;
    std::unique_ptr<const SherpaOnnxOnlineRecognizerResult,decltype(&SherpaOnnxDestroyOnlineRecognizerResult)>
        result(SherpaOnnxGetOnlineStreamResult(e->model,e->stream),SherpaOnnxDestroyOnlineRecognizerResult);
    if (!result || !result->text) return -2;
    std::string text(result->text);
    if (end) {
        if (!e->reset()) return -3;
    } else {
        if (text == e->partial) return 0;
        e->partial = text;
    }
    if (text.size() >= cap) return -4;
    std::memcpy(out,text.c_str(),text.size()+1);
    return !text.empty();
} catch (...) { return -5; }

#include "decoder.hpp"
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    alarm(90);
    std::unique_ptr<Ear> ear(ear_new(argv[1]));
    if (!ear) return 3;
    return serve(ear.get(), ear_reset, ear_push);
}
