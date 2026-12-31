"""Exercise a real native overlay with a resizable, isolated foreground fixture."""
from contextlib import contextmanager
import json
import os
import subprocess
import sys
import time

from .. import SCRIPTS
from ..runtime import Glance, workspace, snapshot
from ..hooks.hosts import Session, install, compile_hosts
from ..hooks.protocol import AG, CLI


@contextmanager
def mac_window(root):
    if os.getenv("GITHUB_ACTIONS") != "true" or os.getenv("RUNNER_ENVIRONMENT") != "github-hosted":
        raise SystemExit("The Mac foreground fixture requires a disposable hosted runner")
    path = root / "screen-fixture"
    subprocess.run(["swiftc", SCRIPTS / "fixtures/fullscreen.swift", "-o", path],
                   check=True, timeout=120)
    process = subprocess.Popen([path, root])
    try:
        deadline = time.monotonic() + 15
        while not (root / "ready").exists():
            assert process.poll() is None and time.monotonic() < deadline, "Missing AppKit desktop"
            time.sleep(0.05)

        def change(full):
            trigger = root / "full"
            if full:
                trigger.touch()
            else:
                trigger.unlink(missing_ok=True)

        def check(_pid, _passive, _visible):
            assert process.poll() is None
            assert not (root / "focus-lost").exists(), "The foreground app lost key status"

        yield {}, change, check
    finally:
        (root / "quit").touch()
        try:
            process.wait(timeout=4)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=4)


def exercise(session, change, check):
    current = session.profile / "game-state.json"
    observed = []

    def wait(label, full, visible, result=None):
        deadline = time.monotonic() + 8
        state = {}
        while time.monotonic() < deadline:
            assert session.proc.poll() is None, "Overlay exited unexpectedly"
            try:
                state = json.loads(snapshot(current))
            except (OSError, json.JSONDecodeError):
                time.sleep(0.02)
                continue
            assert not state["focus"], state
            if (state["full"] == full and state["visible"] == visible and state["passive"] == full
                    and all(state[key] == int(key == result) for key in ("done", "failed", "stopped"))):
                check(session.proc.pid, full, visible)
                observed.append(label)
                return
            time.sleep(0.02)
        raise AssertionError((label, state))

    session.wait_for_mailbox()
    wait("windowed", False, True)
    change(True)
    wait("full-screen idle", True, False)
    session.send(AG, "PreInvocation", invocationNum=0)
    session.expect(AG, "run", 0)
    wait("running", True, False)
    session.send(CLI, "UserPromptSubmit")
    session.send(CLI, "Notification", notificationType="permission_prompt")
    session.expect(CLI, "wait", 0)
    wait("needs input", True, False)
    session.finish(AG, "Stop", "done", 0, fullyIdle=True, terminationReason="NO_TOOL_CALL")
    wait("completion", True, True, "done")
    wait("auto-hide", True, False)
    session.finish(CLI, "StopFailure", "failed")
    wait("failure", True, True, "failed")
    wait("failure cleared", True, False)
    session.send(CLI, "UserPromptSubmit", turn="turn2")
    session.expect(CLI, "run", 0)
    session.finish(CLI, "StopCancelled", "stop", turn="turn2")
    wait("stopped", True, True, "stopped")
    change(False)
    wait("restored", False, True)
    change(True)
    wait("no replay", True, False)
    change(False)
    wait("restored again", False, True)
    return observed


def test(app, root):
    profile = root / "profile"
    project = root / "project"
    home = root / "empty"
    report = root / "report.json"
    for directory in [project, profile, home / "sessions"]:
        directory.mkdir(parents=True)
    env = app.environment(home, profile)
    commands = install(app.binary, project, root, env)
    compile_hosts(commands, root, project, profile)
    if os.name == "nt":
        from .windows import window
    else:
        window = mac_window
    with window(root) as (extra, change, check):
        observer = dict(env, GLANCE_TEST_PROFILE=str(profile), GLANCE_TEST_GAME_MODE="1",
                        ISLAND_MEASURE_REPORT=str(report), **extra)
        proc = app.start("--measure", "90", env=observer, cwd=project, stdout=subprocess.PIPE,
                         stderr=subprocess.PIPE)
        try:
            session = Session(proc, commands, root, project, profile, env)
            cases = exercise(session, change, check)
            (profile / "finish").touch()
            _out, error = proc.communicate(timeout=8)
            assert proc.returncode == 0, error[:200]
            if os.name != "nt":
                check(proc.pid, False, False)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=8)
        metrics = json.loads(report.read_bytes())
        assert metrics["focus_samples"] > 0 and metrics["focus_hits"] == 0, metrics
        return dict(result="pass", game_mode=cases, focus_hits=metrics["focus_hits"],
                    focus_samples=metrics["focus_samples"], native_pointer_passthrough=True,
                    foreground="isolated HWND" if extra else "system foreground")


def main():
    if not __debug__:
        raise SystemExit("Run without -O to keep test assertions enabled")
    with workspace("fullscreen") as root:
        print(json.dumps(test(Glance(sys.argv[1], strict=True), root.resolve())))
