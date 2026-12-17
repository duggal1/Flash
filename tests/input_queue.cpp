#include "../native/InputQueue.hpp"
#include <cassert>
#include <chrono>
#include <cstdio>
#include <random>
#include <thread>
#include <vector>
int main(){
    InputQueue queue;
    std::mt19937 rng(3587);
    std::vector<float> stereo(4096);
    std::vector<double> times;
    unsigned produced=0, consumed=0;
    for (int i=0;i<300;i++) {
        const auto n=1+rng()%2048;
        for (unsigned j=0;j<n;j++) {
            stereo[j*2]=float(produced++);
            stereo[j*2+1]=-1.f;
        }
        const auto start=std::chrono::steady_clock::now();
        assert(queue.push(stereo.data(),n,2));
        queue.drain([&](const float *p,unsigned size){
            for (unsigned k=0;k<size;k++) assert(p[k]==float(consumed++));
        });
        times.push_back(std::chrono::duration<double,std::micro>(std::chrono::steady_clock::now()-start).count());
    }
    assert(consumed==produced);
    std::sort(times.begin(),times.end());
    printf("300 queue push + drain + check, microseconds p50 %.3f p95 %.3f p99 %.3f\n",times[149],times[284],times[296]);
    assert(queue.push(stereo.data(),32,1));
    std::vector<float> overflow(131072);
    assert(!queue.push(overflow.data(),overflow.size(),1));
    assert(!queue.push(stereo.data(),1,1));
    unsigned before=0, gaps=0;
    queue.drain([&](const float *,unsigned n){ if(n) before+=n; else gaps++; });
    assert(before==32 && gaps==1);
    assert(queue.push(stereo.data(),32,1));
    queue.drain([&](const float *,unsigned n){ assert(n==32); });
    assert(queue.push(overflow.data(), overflow.size(), 1));
    unsigned drained = 0;
    queue.drain([&](const float *, unsigned n) {
        assert(n > 0 && n <= 4096);
        drained += n;
    });
    assert(drained == overflow.size());
    queue.close();
    assert(!queue.push(stereo.data(),1,1));
    InputQueue concurrent;
    std::thread producer([&]{
        for(int i=0;i<30000;++i) {
            float f=float(i);
            assert(concurrent.push(&f,1,1));
        }
    });
    unsigned read=0;
    const auto deadline=std::chrono::steady_clock::now()+std::chrono::seconds(2);
    while(read<30000) {
        assert(std::chrono::steady_clock::now()<deadline);
        concurrent.drain([&](const float *p,unsigned size){
            for (unsigned k=0;k<size;k++) assert(p[k]==float(read++));
        });
    }
    producer.join();
    assert(read==30000);
    puts("PASS wrap, interleaving, gap recovery, concurrent order");
}
