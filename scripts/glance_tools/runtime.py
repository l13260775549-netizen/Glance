"""The Python boundary for Glance processes, environment and snapshot files."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory


@contextmanager
def workspace(prefix):
    """Keep the per-script temporary directory prefixes stable for diagnostics."""
    with TemporaryDirectory(prefix=f"glance-{prefix}-") as temp:
        yield Path(temp)


@contextmanager
def instance_lock(folder):
    with (folder / "instance.lock").open("w+b") as lock:
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def snapshot(path):
    """Leave Windows FILE_SHARE_DELETE enabled during atomic replacement."""
    if os.name != "nt":
        return path.read_bytes()
    import _winapi as win
    handle = win.CreateFile(str(path), win.GENERIC_READ, 7, 0, win.OPEN_EXISTING, 0, 0)
    try:
        return win.ReadFile(handle, 65536)[0]
    finally:
        win.CloseHandle(handle)


class Glance:
    """A specific binary. Only commands supporting Wine opt into its launcher."""

    def __init__(self, executable, *, wine=None, strict=False):
        self.binary = Path(executable).resolve(strict=strict)
        self.wine = wine

    def command(self, *args):
        prefix = [self.wine] if self.wine else []
        return [*prefix, str(self.binary), *map(str, args)]

    def native(self, path, *, drive=None):
        if not self.wine:
            return str(path)
        path = Path(path).resolve()
        if drive is not None and path.is_relative_to(drive):
            return "C:\\" + str(path.relative_to(drive)).replace("/", "\\")
        return "Z:" + str(path).replace("/", "\\")

    def environment(self, home, profile, *, drive=None, **extra):
        return dict(os.environ, CODEX_HOME=self.native(home, drive=drive),
                    ISLAND_CONFIG_DIR=self.native(profile, drive=drive), **extra)

    def run(self, *args, **options):
        return subprocess.run(self.command(*args), **options)

    def start(self, *args, **options):
        return subprocess.Popen(self.command(*args), **options)

    def probe(self, env, *, timeout, forbidden=()):
        data = subprocess.check_output(self.command("--probe"), env=env, timeout=timeout)
        for marker in forbidden:
            assert marker not in data
        return json.loads(data)
