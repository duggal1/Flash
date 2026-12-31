"""Run the published sample instructions against the signed bundle's worker, headlessly."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
from queue import Queue
import subprocess
import tempfile
from threading import Thread
import unittest


ROOT = Path(__file__).resolve().parents[2]
SAMPLE = ROOT / "tests/review/dist/tests/review/example.js"
WORKER = ROOT / "Flash.app/Contents/Resources/review/worker.js"


@contextmanager
def process(args, home):
    env = {"PATH": os.environ["PATH"], "TMPDIR": str(home), "HOME": str(home)}
    with subprocess.Popen(["node", *args], cwd=ROOT, env=env, text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        lines = Queue()

        def read():
            for line in child.stdout:
                lines.put(line)
            lines.put(None)

        def next_line():
            line = lines.get(timeout=30)
            if line is None:
                raise RuntimeError("Child exited without a reply")
            return line.strip()

        reader = Thread(target=read, daemon=True)
        reader.start()
        try:
            yield child, next_line
        finally:
            child.stdin.close()
            if child.poll() is None and args[0] == SAMPLE:
                child.terminate()
            try:
                child.wait(timeout=5)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()
            reader.join(timeout=2)


@contextmanager
def sample(*args):
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp).resolve()
        with process([SAMPLE, *args], home) as (_, line):
            line()
            folder = Path(line()).resolve()
            folder.relative_to(home)
            with process([WORKER, home, folder], home) as (child, receive):
                seq = 0

                def call(op, decision=None):
                    nonlocal seq
                    seq += 1
                    packet = {"id": seq, "task": seq, "op": op}
                    if decision is not None:
                        packet["decision"] = decision
                    print(json.dumps(packet), file=child.stdin, flush=True)
                    while True:
                        message = json.loads(receive())
                        if "error" in message:
                            raise RuntimeError(message["error"])
                        if message.get("id") == seq:
                            return message["value"]

                def decide(op, **options):
                    return call("execute", {"plan": {"op": op, **options},
                                            "seen": call("context")["seen"]})

                call("ready")
                yield folder, decide
                call("close")


class PackagedReview(unittest.TestCase):
    def test_download_and_repeat(self):
        with sample() as (_, decide):
            keys = [p + "/export" for p in ["candidate", "control", "unavailable"]]
            result = decide("run", checks=keys)
            self.assertEqual([r["outcome"] for r in result["rows"]], ["failed", "verified", "unknown"])
            self.assertFalse(result["complete"])
            evidence = result["rows"][0]["evidence"][0]
            self.assertEqual(evidence["counts"], {"selected": 3, "downloaded": 3, "missing": 1, "extra": 1})
            self.assertTrue(decide("save", checks=keys[:2])["complete"])
            again = decide("repeat", failuresOnly=True)
            self.assertEqual([r["outcome"] for r in again["rows"]], ["failed", "verified"])
            self.assertNotIn("passed", again["text"])
            self.assertIn("failed", again["text"])

    def test_changed_local_build(self):
        with sample("--pricing") as (folder, decide):
            previous = decide("run", checks=["candidate/group"])["rows"][0]
            self.assertEqual(previous["outcome"], "verified")
            price = folder / "price.js"
            price.write_text(price.read_text().replace(">= 6", "> 6"))
            updated = decide("changed")["rows"][0]
            self.assertNotEqual(previous["build"], updated["build"])
            self.assertEqual(updated["outcome"], "failed")
            self.assertEqual([e["matched"] for e in updated["evidence"]], [True, False])


if __name__ == "__main__":
    unittest.main()
