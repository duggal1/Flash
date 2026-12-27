"""Check the boundary using disposable files and harmless executables only."""
import os
from pathlib import Path
import subprocess
import shutil
from tempfile import TemporaryDirectory


def check():
    shell = Path(__file__).with_name('shell').resolve()
    with TemporaryDirectory() as folder:
        home = Path(folder).resolve() / 'test home'
        home.mkdir()
        outside = home.parent / 'outside'
        outside.write_text('private')

        def run(command):
            return subprocess.run([shell, '-fc', command], env=dict(HOME=str(home), PATH='/usr/bin:/bin'),
                                  cwd=home, capture_output=True, text=True, timeout=10)

        local = run('mkdir Documents && touch ~/blank && echo sample > Documents/a && cp Documents/a copy && cat copy')
        assert local.returncode == 0 and local.stdout.strip() == 'sample', local
        assert (home / 'blank').is_file()
        parents = run('mkdir -p "$HOME/Documents/Project" && cd ~/Documents && cp a Project/b && cmp a Project/b && zip -q archive.zip a && unzip -q archive.zip -d Project && cmp a Project/a')
        assert parents.returncode == 0 and (home / 'Documents/Project/a').read_text() == "sample\n", parents
        def document(option, name, body=""):
            return subprocess.run([shell, option, name], env=dict(HOME=str(home), PATH='/usr/bin:/bin'),
                                  cwd=home, input=body, capture_output=True, text=True, timeout=10)

        text = "Do not execute $(touch here)\nA second line"
        saved = document("--save-text", "Example notes.txt", text)
        assert saved.returncode == 0 and saved.stdout == text, saved
        assert document("--read-text", "Example notes.txt").stdout == text
        assert not (home / "here").exists()
        assert document("--save-text", "../../outside.txt", text).returncode
        (home / "Documents/link.txt").symlink_to(outside)
        assert document("--save-text", "link.txt", text).returncode
        assert document("--read-text", "link.txt").returncode
        assert run('mkdir -p "$HOME/../sibling"').returncode and not (home.parent / 'sibling').exists()
        assert run('ls -a ..').returncode
        assert '42Gi' in run('df -h /').stdout
        sums = run('find Documents -type f -name a -exec shasum -a 256 {} +')
        hashes = [line.split()[0] for line in sums.stdout.splitlines()]
        assert sums.returncode == 0 and len(hashes) == 2 and hashes[0] == hashes[1], sums
        assert run('shasum -a 256 ../outside').returncode
        assert run('perl -e \'sysopen my $f, "../outside", 1 or die; print $f "changed";\'').returncode
        for cmd in ['cat ../outside', 'echo changed > ../outside', '/usr/bin/id', '/usr/bin/python3 -V']:
            result = run(cmd)
            assert result.returncode and 'private' not in result.stdout, (cmd, result)
        if Path('/usr/local/bin/node').is_file():
            shutil.copytree(shell.parent / 'project', home / 'project')
            edit = run('cd project && echo "/* demo */" >> site.css && npm test')
            assert edit.returncode == 0 and "regular price" in edit.stdout, edit
            assert (home / 'project/site.css').read_text().endswith('/* demo */\n')
            denied = run("""node -e 'require("fs").readFileSync("../outside")'""")
            assert denied.returncode != 0 and 'EPERM' in denied.stderr, denied
            (home / 'project/fail.test.js').write_text('throw Error("test failure")')
            assert run('cd project && npm test').returncode != 0
        subprocess.run(['git','init','-q',str(home)], check=True)
        status = run("git status --short")
        assert not status.returncode and "blank" in status.stdout, status
        assert run("git -C .. status").returncode != 0
        assert run("git hash-object ../outside").returncode != 0
        assert run('set -e; osascript -e "set volume output volume 51"').returncode == 0
        assert (home / '.volume').read_text() == '51,false'
        (home / '.commands').unlink()
        (home / '.commands').symlink_to(outside)
        assert run('echo test').returncode
        assert outside.read_text() == 'private'
    print('Disposable home isolation passed')


if __name__ == '__main__':
    check()
