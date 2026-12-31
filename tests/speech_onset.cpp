#include "../native/SpeechOnset.hpp"
#include <cassert>
#include <cstdio>
#include <fstream>
#include <random>
#include <vector>

int main(int argc, char **argv) {
    assert(argc == 2);
    std::ifstream in(argv[1], std::ios::binary);
    std::vector<float> recording;
    for (float x; in.read(reinterpret_cast<char *>(&x), sizeof x);) recording.push_back(x);
    assert(recording.size() > 5000);
    std::mt19937 gen(471);
    std::uniform_real_distribution<float> noise(-1.f, 1.f);
    for (unsigned rate : {8000, 16000, 44100, 48000, 96000}) {
        SpeechOnset detector;
        for (unsigned i=0; i<rate*30; ++i) {
            float sample = i%rate == 0 ? 1.f : i < rate*10 ? 0.f : (i < rate*20 ? 0.0005f : 0.08f)*noise(gen);
            assert(!detector.feed(sample,rate));
        }
        int worst = 0;
        for (int trial=0; trial<100; ++trial) {
            SpeechOnset d;
            for (unsigned i=0; i<rate/2+trial; ++i) assert(!d.feed(noise(gen)*0.0002f,rate));
            int onset=-1, hold=-1;
            for (unsigned i=0; i*16000ull/rate < recording.size(); ++i) {
                float x = recording[i*16000ull/rate]*(0.6f+0.01f*trial);
                if (onset < 0 && std::abs(x) > 0.01) onset=i;
                if (d.feed(x+0.0002f*noise(gen),rate)) {
                    assert(hold<0);
                    hold=i;
                }
            }
            assert(onset>=0 && hold>=0);
            worst=std::max(worst,int(1000.*(hold-onset)/rate));
        }
        printf("%u Hz 100 holds worst %d ms after threshold\n", rate,worst);
        assert(worst < 50);
    }
}
