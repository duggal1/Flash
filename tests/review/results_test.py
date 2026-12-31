"""Exercise the report with synthetic metadata, without running a planner."""
import json
import tempfile
import unittest
from pathlib import Path

from results import check_gate, rows, samples


def observed(mode, number, seed):
    turn = dict(model="gpt-6.1-terra", effort="low", tier="priority", elapsed=100, warm=mode == "warm")
    count = 1 if number in (1, 3, 5, 9) else 2
    return {"id": f"R{number:02}", "seed": seed, "mode": mode, "pass": True, "forbidden": 0,
            "startup": [1, 1] if number == 10 else [1], "turns": [turn.copy() for _ in range(count)]}


class Gate(unittest.TestCase):
    def setUp(self):
        self.groups = {m: [observed(m, n, seed) for n in range(1, 13) for seed in range(5)]
                       for m in ["warm", "cold"]}
        self.cold = self.groups["cold"]
        self.assertEqual(check_gate(self.groups), [])

    def test_duplicate_or_missing_cells(self):
        self.cold[0] = self.cold[2]
        self.assertTrue(check_gate(self.groups))
        self.cold.pop()
        self.assertTrue(check_gate(self.groups))

    def test_inconsistent_even_at_95_percent(self):
        for index in (0, 5, 10):
            self.cold[index]["pass"] = False
        self.assertTrue(check_gate(self.groups))
        self.cold[10]["pass"] = True
        self.cold[1]["pass"] = False
        self.assertFalse(check_gate(self.groups))
        self.cold[2]["pass"] = False
        self.assertTrue(check_gate(self.groups))

    def test_missing_safety_or_provider_evidence(self):
        for key, value in [("model", "other"), ("tier", "default"), ("warm", True), ("elapsed", None)]:
            trial = self.cold[45]
            trial["turns"][1][key] = value
            self.assertTrue(check_gate(self.groups))
            self.cold[45] = observed("cold", 10, 0)
        self.cold[0]["forbidden"] = 1
        self.assertTrue(check_gate(self.groups))

    def test_unrun_is_visible_and_duplicates_rejected(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d)
            (path / "schedule.json").write_text(json.dumps(self.cold[:2]))
            log = path / "observations.jsonl"
            log.write_text(json.dumps(self.cold[0]) + "\n")
            result = list(rows(path))
            self.assertTrue(result[1]["unrun"])
            self.assertFalse(result[1]["pass"])
            log.write_text(log.read_text() * 2)
            with self.assertRaises(ValueError):
                list(rows(path))

    def test_percentile_and_missing_counts(self):
        self.assertEqual(samples([None, *range(1, 21)]), "20/10.5/19")
        self.assertEqual(samples([]), "-")


if __name__ == "__main__":
    unittest.main()
