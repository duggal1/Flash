"""Headless decoder benchmark. Run from the repository root after building Flash.app."""
import array
from math import sin, tau, sqrt
from pathlib import Path
import os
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


def accompaniment(samples, db):
    """An instrumental negative control and speech mixed at a measured RMS ratio."""
    def backing(n):
        track = array.array("f")
        for i in range(n):
            t = i / 16000
            root = (220, 293.66, 196, 164.81)[int(t * 2) % 4]
            phase = tau * root * t
            track.append((1 - (2 * t) % 1) * (sin(phase) + sin(phase * 1.5) + sin(phase * 2)))
        return track

    yield "", backing(48000).tobytes()
    for reference, pcm in samples:
        speech = memoryview(pcm).cast("f")
        track = backing(len(speech))
        gain = 10 ** (db / 20) * sqrt(sum(x*x for x in speech) / sum(x*x for x in track))
        yield reference, array.array("f", (x + gain*y for x, y in zip(speech, track))).tobytes()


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
    assert len(samples) == 8, "Expected the complete reference set"
    start = perf_counter()
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        assert receive() == ""
        assert not push(bytes(5120 * 4), True)
        print(f"Worker ready including silence warmup {(perf_counter() - start) * 1000:.1f} ms")
        levels = [int(db) for db in os.getenv("FLASH_MIX_DB", "-20").split(",")]
        batches = [("clean", samples * 2)]
        batches.extend((f"music {db} dB", accompaniment(samples, db)) for db in levels)
        for label, batch in batches:
            correct = partials = spoken = 0
            elapsed.clear()
            final.clear()
            for reference, pcm in batch:
                start = perf_counter()
                partial = False
                for offset in range(0, len(pcm), 2048):
                    last = perf_counter()
                    end = offset + 2048 >= len(pcm)
                    text = push(pcm[offset:offset + 2048], end)
                    if not reference:
                        assert not text, f"Instrumental input produced {text!r}"
                    partial |= bool(text) and not end
                done = perf_counter()
                final.append((done - last) * 1000)
                elapsed.append((done - start) * 1000)
                partials += partial
                spoken += bool(reference)
                if normalize(reference) == normalize(text):
                    correct += 1
                else:
                    print(f"{label} expected {reference!r}, got {text!r}")
            print(label)
            print(f"Median total {median(elapsed):.1f} ms, last block {median(final):.1f} ms")
            print(f"Exact {correct}/{len(elapsed)}, partials {partials}/{len(elapsed)}")
            assert partials == spoken
            assert correct == len(elapsed)
        worker.stdin.close()
        assert worker.wait(timeout=10) == 0


if __name__ == "__main__":
    model = Path.home() / "Library/Application Support/studio.flash.desktop/Models-v1/listen"
    benchmark(sys.argv[1:] or ["Flash.app/Contents/MacOS/FlashASR", model],
              list(recordings(Path(".sdk/test-speech"))))
