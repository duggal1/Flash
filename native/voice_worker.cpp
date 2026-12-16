#include "speak.cpp"
#include <cstdint>
#include <cstdio>
#include <unistd.h>

static bool size_frame(int32_t n) {
    return fwrite(&n,sizeof(n),1,stdout)==1;
}
static bool deliver(void *,const float *samples,size_t n) {
    if (!n) return true;
    return n<=1600 && size_frame(static_cast<int32_t>(n)) &&
        fwrite(samples,sizeof(float),n,stdout)==n && fflush(stdout)==0;
}
int main(int argc,char **argv) {
    if (argc!=3) return 2;
    alarm(60);
    std::unique_ptr<Voice> voice(voice_new(argv[1],argv[2]));
    if (!voice || !size_frame(0) || fflush(stdout)!=0) return 3;
    alarm(0);
    for (;;) {
        uint32_t header[2];
        auto got=fread(header,1,sizeof(header),stdin);
        if (!got && feof(stdin)) return 0;
        if (got!=sizeof(header)) return 4;
        auto [size,male]=header;
        if (size>65536 || male>1) return 5;
        std::string text(size,'\0');
        if (fread(text.data(),1,size,stdin)!=size || text.find('\0')!=std::string::npos) return 6;
        alarm(30);
        int state=voice_run(voice.get(),text.c_str(),male,nullptr,deliver);
        alarm(0);
        if (!size_frame(state==1 ? 0 : -1) || fflush(stdout)!=0) return 7;
    }
}
