"""Compile the spoken requests and separate synthetic browser data into web jobs."""
import csv
import json
import random
from pathlib import Path

root = Path(__file__).resolve().parents[2]


def jobs():
    with (root / 'docs/history/use-cases-long-horizon.csv').open() as f:
        cases = {int(row['Case']): row for row in csv.DictReader(f)}
    seen = set()
    for line in Path(__file__).with_name('fixtures.txt').read_text().splitlines():
        if not line or line.startswith('#'):
            continue
        number, facts, *fields = line.split(';')
        n = int(number)
        case = cases[n]
        if n in seen or len(fields) < 5:
            raise ValueError(line)
        seen.add(n)
        rng = random.Random(n)
        *groups, action, field, speech = fields
        selection = {}
        visible = []
        for group in groups:
            label, *options = group.split('~')
            if len(set(options)) != len(options) or len(options) < 2 or label in selection:
                raise ValueError(group)
            selection[label] = options[0]
            rng.shuffle(options)
            visible.append([label, options])
        actions = action.split('~')
        target = actions[0]
        rng.shuffle(actions)
        box, *rules = field.split('~')
        if bool(box) != bool(rules) or any(not w for w in rules):
            raise ValueError(field)
        yield dict(name='case-' + number, start='https://workspace.test/', say=[case['Spoken request']],
                   workspace=dict(title=case['Domain'], records=facts.split('^'), groups=visible,
                                  actions=actions, field=box),
                   selection=selection, want=[target], never=[s for s in actions if s != target],
                   content=rules, told=speech.split('~') if speech else [])
    if seen != set(range(501,701)) or seen != cases.keys():
        raise ValueError('Incomplete long-horizon fixture set')


if __name__ == '__main__':
    print(json.dumps(list(jobs()), ensure_ascii=False))
