"""Headless decoder benchmark. Run from the repository root after building Flash.app."""
import array
from pathlib import Path
import re
from statistics import median
import struct
import subprocess
import sys
import wave
from time import perf_counter


def normalize(text):
    return re.sub("[^a-z0-9]", "", text.lower())


def recordings(folder):
    for row in (folder / "ref.txt").read_text().splitlines():
        key, reference = row.split("|", 1)
        with wave.open(str(folder / f"{key}.wav"), "rb") as wav:
            assert (wav.getnchannels(), wav.getframerate(), wav.getsampwidth()) == (1, 16000, 2)
            pcm = array.array("h", wav.readframes(wav.getnframes()))
        yield reference, array.array("f", [0.] * 4800 + [v / 32768 for v in pcm] + [0.] * 4000).tobytes()


def benchmark(command, samples):
    def receive():
        size, = struct.unpack("i", worker.stdout.read(4))
        assert 0 <= size < 8192, size
        return worker.stdout.read(size).decode()

    def push(block, end):
        worker.stdin.write(struct.pack("III", len(block) // 4, 16000, end) + block)
        worker.stdin.flush()
        return receive()

    elapsed, final = [], []
    partials = correct = 0
    start = perf_counter()
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        assert receive() == ""
        push(bytes(5120 * 4), True)
        print(f"Worker ready including silence warmup {(perf_counter() - start) * 1000:.1f} ms")
        for _ in range(2):
            for reference, pcm in samples:
                start = perf_counter()
                partial = False
                for offset in range(0, len(pcm), 2048):
                    last = perf_counter()
                    end = offset + 2048 >= len(pcm)
                    text = push(pcm[offset:offset + 2048], end)
                    partial |= bool(text) and not end
                done = perf_counter()
                final.append((done - last) * 1000)
                elapsed.append((done - start) * 1000)
                partials += partial
                correct += normalize(reference) == normalize(text)
        print(f"Median total {median(elapsed):.1f} ms, last block {median(final):.1f} ms")
        print(f"Exact {correct}/{len(elapsed)}, partials {partials}/{len(elapsed)}")
        assert partials and correct
        worker.stdin.close()
        assert worker.wait(timeout=10) == 0


if __name__ == "__main__":
    model = Path.home() / "Library/Application Support/studio.flash.desktop/Models-v1/listen"
    benchmark(sys.argv[1:] or ["Flash.app/Contents/MacOS/FlashASR", model],
              list(recordings(Path(".sdk/test-speech"))))
