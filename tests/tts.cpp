#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
extern "C" void *voice_new(const char *, const char *);
extern "C" int voice_run(void *, const char *, bool, void *,
                         bool (*)(void *, const float *, size_t));
extern "C" void voice_free(void *);
using Clock = std::chrono::steady_clock;
auto start = Clock::now();
double ms() {
  return std::chrono::duration<double, std::milli>(Clock::now() - start)
      .count();
}
bool writePCM(void *f, const float *p, size_t n) {
  if (!n)
    return true;
  double sum = 0;
  for (size_t i = 0; i < n; i++)
    sum += p[i] * p[i];
  printf("chunk %zu, RMS %.6f, %.2f ms\n", n, sqrt(sum / n), ms());
  fflush(stdout);
  return std::isfinite(sum) && fwrite(p, sizeof(float), n, (FILE *)f) == n;
}
int main(int argc, char **argv) {
  if (argc < 3)
    return 1;
  void *v = voice_new(argv[1], argv[2]);
  if (!v)
    return 3;
  printf("Load/convert %.2f ms\n", ms());
  fflush(stdout);
  auto f = fopen("hello.f32", "wb");
  if (!f) return 4;
  start = Clock::now();
  int r = voice_run(v, "Hello, this is a test.", argc > 3, f, writePCM);
  fclose(f);
  voice_free(v);
  return r == 1 ? 0 : 4;
}
