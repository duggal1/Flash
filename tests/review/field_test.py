"""Unit tests use synthetic numbers in temporary files. No participant data."""
import contextlib
import csv
import io
from pathlib import Path
import tempfile
import unittest
from field import create, score, assignments, TEAM


def rewrite(path, update):
    with path.open(newline="") as f:
        reader=csv.DictReader(f)
        rows=list(reader)
        header=reader.fieldnames
    for r in rows:
        update(r)
    with path.open("w",newline="") as f:
        writer=csv.DictWriter(f,fieldnames=header)
        writer.writeheader()
        writer.writerows(rows)


class Protocol(unittest.TestCase):
    def setUp(self):
        folder=tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder=Path(folder.name)/"trial"
        create(self.folder)
        self.cases=self.folder/"cases.csv"
        self.people=self.folder/"people.csv"

    def ready(self):
        rewrite(self.cases,lambda r:r.update(speak_s=0,listen_s=0,repair_s=0,other_active_s=0,
            inspect_s=5 if r["tool"]=="voice" else 10,wall_s=12,correct=1,missed_defect=0,
            unsupported=0,incident=0,rescued=0,secure_handoff=0))
        rewrite(self.people,lambda r:r.update(limits_keyboard=1,days_chose_flash_week2=3,
            usual_setup_s=1,text_setup_s=1,voice_setup_s=1))

    def check(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return score(self.folder)

    def test_balance(self):
        cases=list(assignments())
        self.assertEqual(len(cases),144)
        for p in TEAM:
            rows=[r for r in cases if r[0]==p]
            self.assertEqual(len(set(r[-1] for r in rows)),18)
        with self.assertRaises(FileExistsError):
            create(self.folder)
        with self.assertRaisesRegex(ValueError,"Incomplete data"):
            self.check()

    def test_incident_and_time(self):
        self.ready()
        self.assertTrue(self.check())
        rewrite(self.cases,lambda r:r.update(incident=int(r["participant"]=="P1")))
        self.assertFalse(self.check())
        rewrite(self.cases,lambda r:r.update(incident=0,listen_s=15))
        with self.assertRaisesRegex(ValueError,"Inconsistent"):
            self.check()

    def test_text_comparator_and_wall_tail_are_reported_separately(self):
        self.ready()
        rewrite(self.cases, lambda r: r.update(wall_s=90) if r["participant"]=="P1" else None)
        output=io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertTrue(score(self.folder))
        self.assertIn("text median paired attention saving 0.0%", output.getvalue())
        self.assertIn("voice median paired attention saving 49.2%", output.getvalue())
        self.assertEqual(output.getvalue().count("p95 wall seconds 90.0"),3)

    def test_counts_failures_and_setup(self):
        self.ready()
        rewrite(self.people,lambda r:r.update(voice_setup_s=15))
        self.assertFalse(self.check())
        self.ready()
        rewrite(self.cases,lambda r:r.update(correct=int(r["participant"]!="P4" or r["tool"]!="voice")))
        self.assertFalse(self.check())

    def test_no_retention_and_unusable_assignment(self):
        self.ready()
        rewrite(self.people,lambda r:r.update(days_chose_flash_week2=2))
        self.assertFalse(self.check())
        rewrite(self.cases,lambda r:r.update(variant="replaced"))
        with self.assertRaises(ValueError):
            self.check()


if __name__=="__main__":
    unittest.main()
