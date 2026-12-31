"""Installation, independent native process fixtures and desktop observation."""
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import subprocess
from threading import Lock
import time
import tomllib

from .. import SCRIPTS
from ..runtime import snapshot
from .protocol import APP, CLI, CONFIG, EXE, HOSTS, KIMI, PRIVATE, QWEN, SESSION, hook_group, packet, verify_reply

def invoke(args, env, cwd, data=b""):
    result = subprocess.run(args, env=env, cwd=cwd, input=data, capture_output=True, timeout=15)
    assert PRIVATE.encode() not in result.stdout + result.stderr
    assert result.returncode == 0, (Path(args[0]).name, args[1], result.returncode, result.stderr[:300])
    return result.stdout


def install(binary, project, root, env):
    """Read the real generated configuration in a disposable workspace."""
    commands = {}
    for client, file in CONFIG.items():
        invoke([binary, "--install-hooks", client, project], env, project)
        hooks = json.loads((project / file).read_bytes())
        group = hook_group(client, hooks)
        handlers = {}
        for event, entries in group.items():
            entry, = entries
            handler, = entry.get("hooks", [entry])
            if client == QWEN:
                assert handler["args"] == ["--hook", QWEN]
                assert Path(handler["command"]).samefile(binary)
            handlers[event] = handler["command"]
        commands[client] = handlers

    # Kimi is user-scoped. Place the preview only in the test's mock home.
    path = root / "mock-home" / ".kimi-code" / "config.toml"
    path.parent.mkdir(parents=True)
    path.write_bytes(invoke([binary, "--hooks-config", KIMI], env, project))
    hooks = tomllib.loads(path.read_text(encoding="utf-8"))["hooks"]
    commands[KIMI] = {hook["event"]: hook["command"] for hook in hooks}
    return commands


def compile_hosts(commands, root, project, profile):
    """Pin the commands from the newly installed project into a test fixture."""
    build_env = dict(os.environ, TEST_PROJECT=str(project), TEST_PROFILE=str(profile))
    for client, events in commands.items():
        # All observed events in a client must use the same installed handler.
        command, = set(events.values())
        if client != QWEN:
            wait = " | Write-Output" if os.name == "nt" and client in (CLI, APP) else ""
            assert command.endswith(" --hook " + client + wait)
        build_env["TEST_" + client.upper().replace("-", "_")] = command
    if os.name == "nt":
        # Under Git Bash the first git.exe may be ucrt64/bin/git.exe,
        # mingw64/bin/git.exe or another architecture-specific build.
        # Locate its installation without relying on a particular prefix.
        git = Path(shutil.which("git")).resolve()
        roots = [git.parents[1], git.parents[2]]
        if os.environ.get("ProgramFiles"):
            roots.append(Path(os.environ["ProgramFiles"]) / "Git")
        shell = next((base / s for base in roots
                      for s in ("usr/bin/bash.exe", "usr/bin/sh.exe", "bin/bash.exe")
                      if (base / s).is_file()), None)
        if shell is None:
            raise RuntimeError("Git for Windows shell is required for the Kimi hook")
        build_env["TEST_GIT_SHELL"] = str(shell)
    source = SCRIPTS / "fixtures" / "hook_host.rs"
    runner = root / ("hook-fixture" + EXE)
    subprocess.run(["rustc", "--edition=2021", source, "-o", runner],
                   env=build_env, cwd=root, check=True, timeout=60)
    for host in (*HOSTS.values(), "Claude Code", "unknown-client"):
        shutil.copy2(runner, root / (host + EXE))


class Session:
    """Sends through the host process, observes only the published test snapshot."""

    def __init__(self, proc, commands, root, project, profile, env):
        self.proc = proc
        self.commands = commands
        self.root = root
        self.project = project
        self.profile = profile
        self.env = env
        self.mailbox = profile / "glance-events-v1"
        self.states = set()
        self.deliveries = Counter()
        self.lock = Lock()

    def wait(self, label, predicate, limit=10):
        seen = []
        deadline = time.monotonic() + limit
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                _, err = self.proc.communicate(timeout=5)
                detail = "redacted" if any(marker.encode() in err for marker in (PRIVATE, SESSION)) else (
                    err[:500].decode("utf-8", "replace").strip()
                )
                raise RuntimeError(f"Window exited early ({self.proc.returncode}) at {label}: {detail}")
            try:
                data = snapshot(self.profile / "hook-state.json")
                assert PRIVATE.encode() not in data and SESSION.encode() not in data
                rows = json.loads(data)
                seen[:] = rows
                live = {row["source"]: row for row in rows}
                assert len(live) == len(rows), ("duplicate session or rejected host", rows)
                for row in rows:
                    assert row["percent"] == (100 if row["status"] == "done" else None), row
                if predicate(live):
                    self.states.update(r["status"] for r in rows)
                    return live
            except (FileNotFoundError, PermissionError, json.JSONDecodeError):
                pass
            time.sleep(0.025)
        raise AssertionError((label, "timeout", seen))

    def expect(self, client, status, work=None):
        def ready(rows):
            task = rows.get(client)
            return task and task["status"] == status and (work is None or task["work"] == work)
        return self.wait((client, status, work), ready)[client]

    def send(self, client, event, *, turn="turn1", host=None, markers=None, **fields):
        assert event in self.commands[client], (client, event)
        payload, context = packet(client, event, self.project, turn, fields)
        name = host or HOSTS[client]
        out = invoke([self.root / (name + EXE), client], {**self.env, **context, **(markers or {})},
                     self.project, payload)
        verify_reply(client, event, out)
        with self.lock:
            self.deliveries[client, event] += 1

    def finish(self, client, event, expected, work=None, **fields):
        # A completion frame is temporary. Observe it while the host runs,
        # even if the shell takes longer to exit than the overlay holds it.
        with ThreadPoolExecutor(max_workers=1) as pool:
            sent = pool.submit(self.send, client, event, **fields)
            try:
                self.expect(client, expected, work)
            finally:
                sent.result()

    def batch(self, *items):
        # Each delivery launches an independent executable and shell.
        with ThreadPoolExecutor(max_workers=6) as pool:
            futures = [pool.submit(self.send, client, event, **options)
                       for client, event, options in items]
            for future in futures:
                future.result()

    def wait_for_mailbox(self):
        deadline = time.monotonic() + 10
        while not self.mailbox.is_file():
            if self.proc.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("Native window failed to open the isolated mailbox")
            time.sleep(0.025)
