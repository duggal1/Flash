#include <sherpa-onnx/c-api/c-api.h>
#include <algorithm>
#include <memory>
#include <string>

struct Voice {
    const SherpaOnnxOfflineTts *voices[2]{};
    ~Voice() {
        for (auto tts : voices) if (tts) SherpaOnnxDestroyOfflineTts(tts);
    }
};

extern "C" Voice *voice_new(const char *path, const char *resources) try {
    auto voice = std::make_unique<Voice>();
    const std::string data = std::string(resources)+"/espeak-ng-data";
    for (int i=0;i<2;i++) {
        const std::string name = i ? "ryan" : "lessac";
        const std::string model = std::string(path)+"/en_US-"+name+"-low.onnx";
        const std::string tokens = std::string(resources)+"/"+name+".txt";
        SherpaOnnxOfflineTtsConfig c{};
        c.model.provider = "cpu";
        c.model.num_threads = 2;
        c.model.vits.model = model.c_str();
        c.model.vits.tokens = tokens.c_str();
        c.model.vits.data_dir = data.c_str();
        c.max_num_sentences = 1;
        auto tts = voice->voices[i] = SherpaOnnxCreateOfflineTts(&c);
        if (!tts || SherpaOnnxOfflineTtsSampleRate(tts)!=16000) return nullptr;
    }
    return voice.release();
} catch (...) { return nullptr; }

extern "C" void voice_free(Voice *v) { delete v; }
extern "C" int voice_run(Voice *v, const char *text, bool male, void *ctx,
                         bool (*sink)(void *, const float *, size_t)) try {
    if (!sink(ctx,nullptr,0)) return 0;
    std::unique_ptr<const SherpaOnnxGeneratedAudio,decltype(&SherpaOnnxDestroyOfflineTtsGeneratedAudio)>
        audio(SherpaOnnxOfflineTtsGenerate(v->voices[male],text,0,1.f),SherpaOnnxDestroyOfflineTtsGeneratedAudio);
    if (!audio || !audio->samples || audio->n<=0 || audio->sample_rate!=16000) return -1;
    for (int i=0;i<audio->n;i+=1600) {
        if (!sink(ctx,audio->samples+i,std::min(1600,audio->n-i))) break;
    }
    return 1;
} catch (...) { return -2; }
