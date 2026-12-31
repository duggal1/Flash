#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>

// The capture delivery queue owns this detector. It can request a short
// playback hold, never stop a task, drop input or authorize an action.
class SpeechOnset {
    unsigned samples = 0, run = 0, refractory = 0, evidence = 0;
    bool sustained = false;
    float peak = 0, low = 1, high = 0;
    float energy = 0, change = 0, prior = 0, floor = 0.001f;
public:
    // Upgrade only a live hold. A single transient always expires quickly.
    bool takeSustained() {
        bool result = sustained;
        sustained = false;
        return result;
    }
    bool feed(float x, unsigned rate) {
        if (!std::isfinite(x)) { *this = {}; return false; }
        energy += x*x;
        peak = std::max(peak,std::abs(x));
        change += (x-prior)*(x-prior);
        prior = x;
        if (++samples < rate/200) return false;
        const float rms = std::sqrt(energy/samples);
        const bool voiced = peak < rms*5.f && rms > std::max(0.002f, 3.f*floor) && change > energy*0.00001f;
        const bool harmonic = change < 0.9f*energy;
        if (!run) low = high = rms;
        low = std::min(low,rms);
        high = std::max(high,rms);
        if (!voiced) floor += (std::min(rms, 0.025f)-floor)*0.04f;
        samples = 0;
        peak = energy = change = 0;
        run = voiced ? std::min(run+1, 5u) : 0;
        if (refractory) {
            if (refractory > 132 && voiced && ++evidence == 16) sustained = true;
            --refractory;
            return false;
        }
        if (run != 4) return false;
        if (!harmonic && high < low*1.5f) return false;
        evidence = 0;
        refractory = 160;
        return true;
    }
};
