#include "../native/listen.cpp"
#include <chrono>
#include <vector>
using Clock = std::chrono::steady_clock;
double ms(Clock::time_point t) {
  return std::chrono::duration<double, std::milli>(Clock::now() - t).count();
}
int main(int argc, char **argv) {
  if (argc < 3)
    return 2;
  auto start = Clock::now();
  std::unique_ptr<Ear> e(ear_new(argv[1]));
  if (!e)
    return 1;
  printf("Load %.2f ms\n", ms(start));
  for (int a = 2; a < argc; a++) {
    auto f = fopen(argv[a], "rb");
    if (!f)
      return 3;
    float x[512];
    char result[8192] = {};
    size_t count = 0;
    auto t = Clock::now();
    float lead[5120]{};
    if(ear_push(e.get(),lead,5120,16000,false,result,sizeof(result))<0) return 4;
    while (true) {
      size_t n = fread(x, sizeof(float), 512, f);
      count += n;
      int r = ear_push(e.get(), x, n, 16000, !n, result, sizeof(result));
      if (r < 0) {
        fprintf(stderr, "Decoder error %d\n", r);
        return 4;
      }
      if (r)
        printf("%s %zu %s %.2f ms %s\n", argv[a], count,
               !n ? "final" : "partial", ms(t), result);
      if (!n)
        break;
    }
    printf("%s total %.2f ms for %zu samples\n", argv[a], ms(t), count);
    fclose(f);
  }
}
