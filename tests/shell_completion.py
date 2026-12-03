"""Exercise real Tab keystrokes in isolated interactive Bash and Zsh sessions."""
import errno
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time


def check(shell, args, setup, tool, managed=False):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "defaults export.csv").write_text("NAME,DEFAULT_VALUE\nPARAM,1\n")
        (root / "collected defaults.dmbundle").write_text(
            "DM-UPGRADE-DEFAULTS 1\nV8.1.4.988-Build(2026.01.01-2)ENT Pack2\n"
            "1,1,0\nNAME,DEFAULT_VALUE,IS_NULL\nPARAM,2,0\n"
        )
        (root / "prod instance.dmbundle").write_text(
            "DM-UPGRADE-INSTANCE 1\nV8.1.4.80-Build(2025.07.28-285229)ENT Pack24\n"
            "1\nNAME,PARA_VALUE,FILE_VALUE\nCAST_DIGIT_MODE,0,0\n"
        )
        (root / "review config.toml").write_text(
            'low_version="V8.1.4.80-Build(2025.07.28-285229)ENT Pack24"\n'
            'high_version="V8.1.4.116-Build(2025.09.09-292243)ENT Pack6"\n'
        )
        env = dict(os.environ, HOME=tmp, ZDOTDIR=tmp, DAMENG_CLI_HOME=tmp,
                   TERM="xterm", INPUTRC="/dev/null", PATH=str(tool.parent) + os.pathsep + os.environ["PATH"])
        command = "dm-database-upgrade-remind"
        if managed:
            env["DM_PLUGIN_HOME"] = str(root / "dm")
            package = root / "package"
            package.mkdir()
            shutil.copy2(tool, package / "dm-database-upgrade-remind")
            shutil.copy2(Path(__file__).resolve().parents[1] / "dm-plugin.toml", package)
            subprocess.run(["dm", "install", str(package)], env=env, check=True, capture_output=True)
            command = "dm @guangl/dm-database-upgrade-remind"
        pid, fd = pty.fork()
        if pid == 0:
            os.chdir(tmp)
            os.execve(shutil.which(shell), [shell, *args], env)
        try:
            # The line editor expands each Tab before the shell parses the command.
            script = [
                setup,
                f"{command} add 'V8.1.4.987-Build(2026.01.01-1)ENT Pack2'",
                ("dm @guangl/dm-database-upgrade-r\t" if managed else "dm-database-upgrade-remind ") + "imp\tV8.1.4.987\tdefa\t > imported",
                f"{command} import --bu\tcollec\t > bundle-receipt",
                f"{command} compare --conf\trev\t > report",
                f"{command} compare --fro\tprod\\ i\t --to V8.1.4.116\t > instance-report",
                f"{command} dif\t--bef\tprod\\ i\t --aft\tprod\\ i\t --exit-c\t > snapshot-diff",
                f"{command} compare 8.1.4.80 8.1.4.116",
                "exit",
            ]
            os.write(fd, ("\n".join(script) + "\n").encode())
            transcript = bytearray()
            end = time.monotonic() + 12
            while time.monotonic() < end:
                if select.select([fd], [], [], end - time.monotonic())[0]:
                    try:
                        chunk = os.read(fd, 8192)
                    except OSError as exc:
                        if exc.errno != errno.EIO:
                            raise
                        break
                    if not chunk:
                        break
                    transcript.extend(chunk)
            assert "用整型列与小数常量的比较查询核对结果" in transcript.decode(errors="replace")
            for filename, expected in [("snapshot-diff", "实例参数快照对照"), ("instance-report", "运行值、文件值均与目标默认值一致"),("imported", "已导入"), ("bundle-receipt", "已导入"), ("report", "| CAST_DIGIT_MODE | 1 | 0 |")]:
                file = root / filename
                if not file.exists() or expected not in file.read_text():
                    raise AssertionError(f"{shell} completion failed for {filename}: {transcript.decode(errors='replace')}")
        finally:
            os.close(fd)
            if not os.waitpid(pid, os.WNOHANG)[0]:
                try:
                    os.kill(pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                os.waitpid(pid, 0)


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve()
    check("bash", ["--noprofile", "--norc", "-i"], 'eval "$(dm-database-upgrade-remind --completions bash)"', exe)
    check("zsh", ["-f", "-i"], "autoload -Uz compinit && compinit -i -D; source <(dm-database-upgrade-remind --completions zsh)", exe)
    check("zsh", ["-f", "-i"], "mkdir funcs; dm-database-upgrade-remind --completions zsh > funcs/_dm-database-upgrade-remind; fpath=($PWD/funcs $fpath); autoload -Uz compinit && compinit -i -D", exe)
    if "--dm" in sys.argv[2:]:
        check("bash", ["--noprofile", "--norc", "-i"], 'eval "$(dm completions bash)"', exe, managed=True)
        check("zsh", ["-f", "-i"], "autoload -Uz compinit && compinit -i -D; source <(dm completions zsh)", exe, managed=True)
