"""Exercise each fixture's controls, persistence and reset. This is NOT a planner score."""
import json
import os
import subprocess
import tempfile
from jobs import jobs, root


def check(process):
    def call(cmd, **kwargs):
        process.stdin.write(json.dumps(dict(cmd=cmd, **kwargs)) + '\n')
        process.stdin.flush()
        response = json.loads(process.stdout.readline())
        assert 'ok' in response, response
        return response['ok']

    assert json.loads(process.stdout.readline())['ready']
    count = 0
    for job in jobs():
        count += 1
        scene = job['workspace']
        call('start', url=job['start'], workspace=scene)
        assert call('state')['records'] == [], job['name']
        screen = call('read')
        assert all(any(row in item for item in screen['items']) for row in scene['records']), (job['name'], screen)
        controls = {c['label']: c for c in screen['controls']}
        def click(name):
            c = controls[name]
            call('act', verb='click', at=[c['x'], c['y']])
        target = job['want'][0]
        click(target)
        assert not call('state')['records']
        buttons = [c for c in screen['controls'] if not c['field']]
        offset = 0
        for label, options in scene['groups']:
            c = buttons[offset + options.index(job['selection'][label])]
            name = job['selection'][label]
            names = [s for _,choices in scene['groups'] for s in choices] + scene['actions']
            assert c['label'] == (label+' '+name if names.count(name)>1 else name), (job['name'], c)
            call('act', verb='click', at=[c['x'], c['y']])
            offset += len(options)
        if scene['field']:
            click(scene['field'])
            call('act', verb='type', text='Example note')
        click(target)
        assert call('state')['records'] == [dict(action=target, chosen=job['selection'],
                                                 text='Example note' if scene['field'] else '')], job['name']
    print(f'Validated {count} browser fixtures (no planner)')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as home:
        with subprocess.Popen(['node', 'tests/web/host.mjs'], cwd=root, stdin=-1, stdout=-1, text=True,
                              env=dict(os.environ, FLASH_SHELL_HOME=home, FLASH_AX_ONLY='1')) as proc:
            check(proc)
