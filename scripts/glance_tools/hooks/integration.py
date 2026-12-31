"""Exercise installed hooks through independent local client fixtures.

Usage: python3 scripts/check-integration.py PATH_TO_GLANCE
Requires Python 3.11+, rustc and a native Windows or macOS desktop. No client,
network connection, login, provider API or access to user projects is needed.
"""
import json
import shutil
import subprocess
import sys

from ..runtime import Glance, workspace
from .hosts import Session, compile_hosts, install, invoke
from .protocol import AG, APP, CLI, CONFIG, EXE, HOSTS, KIMI, PRIVATE, QWEN


def start_clients(session):
    send, batch, wait = session.send, session.batch, session.wait
    session.wait_for_mailbox()
    # A valid envelope from the wrong process, Claude Code and a host carrying
    # Claude Code markers must produce no task, even when Glance is running.
    batch((AG, "PreInvocation", dict(host="Claude Code", invocationNum=0)),
          (AG, "PreInvocation", dict(host="unknown-client", invocationNum=0)),
          (AG, "PreInvocation", dict(markers={"CLAUDECODE": "1"}, invocationNum=0)),
          (CLI, "UserPromptSubmit", dict(markers={"GROK_SESSION_ID": "mismatch"})),
          (QWEN, "UserPromptSubmit", dict(markers={"CLAUDE_CODE_ENTRYPOINT": "cli"})),
          (KIMI, "TurnStarted", dict(host="Claude Code")),
          (APP, "beforeSubmitPrompt", dict(client_identifier="claude-code")))
    # A subsequent valid event is a barrier for preceding mailbox deliveries.
    send(AG, "SessionStart")
    send(CLI, "UserPromptSubmit", turn="barrier")
    first = wait("rejected origins", lambda rows: CLI in rows)
    assert set(first) == {CLI} and first[CLI]["key"] == "1", first
    batch((AG, "PreInvocation", dict(invocationNum=0)),
          (CLI, "UserPromptSubmit", {}),
          (APP, "beforeSubmitPrompt", {}),
          (KIMI, "TurnStarted", {}),
          (QWEN, "UserPromptSubmit", {}))
    # The barrier and the first real CLI turn share a client name. A frame
    # containing all five clients can still show the earlier barrier.
    live = wait("parallel clients", lambda rows: set(rows) == set(HOSTS)
                and rows[CLI]["key"] != first[CLI]["key"])
    assert all(r["status"] == "run" and r["work"] == 0 for r in live.values())
    assert len({r["key"] for r in live.values()}) == len(HOSTS)
    assert first[CLI]["key"] != live[CLI]["key"]

    return live


def exercise_operations(session):
    send, batch, expect = session.send, session.batch, session.expect
    tool = dict(toolCall={"id": "t1", "name": "run_command", "args": {"command": PRIVATE}})
    batch((KIMI, "PreToolUse", dict(tool_call_id="t1", tool_name="Shell")),
          (QWEN, "PreToolUse", dict(tool_use_id="t1")))
    send(KIMI, "PermissionRequest", tool_call_id="t1", tool_name="Shell")
    expect(KIMI, "wait", 0)
    send(KIMI, "PermissionResult", tool_call_id="t1", tool_name="Shell")
    expect(KIMI, "run", 0)
    batch((CLI, "Notification", dict(notificationType="permission_prompt")),
          (AG, "PreToolUse", tool),
          (APP, "postToolUse", dict(tool_use_id="t1")),
          (KIMI, "PostToolUse", dict(tool_call_id="t1", tool_name="Shell")),
          (QWEN, "PostToolUse", dict(tool_use_id="t1")))
    expect(CLI, "wait", 0)
    for client in [APP, KIMI, QWEN]:
        expect(client, "run", 1)
    batch((AG, "PostToolUse", tool), (AG, "PostToolUse", tool),
          (CLI, "PreToolUse", dict(toolUseId="t1")),
          (KIMI, "PostToolUseFailure", dict(tool_call_id="t2", tool_name="Shell")),
          (QWEN, "PostToolUseFailure", dict(tool_use_id="t2")),
          (APP, "postToolUse", dict(tool_use_id="t1")))
    expect(CLI, "run", 0)
    expect(KIMI, "run", 2)
    expect(QWEN, "run", 2)
    send(AG, "PostInvocation", invocationNum=0)
    batch((CLI, "PostToolUse", dict(toolUseId="t1")),
          (AG, "Stop", dict(terminationReason="NO_TOOL_CALL", fullyIdle=False)),
          (APP, "postToolUseFailure", dict(tool_use_id="t2")))
    expect(CLI, "run", 1)
    expect(APP, "run", 2)
    expect(AG, "run", 1)
    # Multiple independent processes submit eight tool completions twice.
    batch(*[(AG, "PostToolUse", dict(toolCall={"id": f"burst{i % 8}"})) for i in range(16)])
    expect(AG, "run", 9)
    # Tool errors and partial idle signals alone cannot finalize a task.
    send(CLI, "PostToolUseFailure", toolUseId="t2")
    expect(CLI, "run", 2)
    session.finish(AG, "Stop", "done", 9, terminationReason="NO_TOOL_CALL", fullyIdle=True)
    session.finish(CLI, "Stop", "done", 2, reason="end_turn")
    session.finish(APP, "stop", "done", 2, status="completed")
    session.finish(KIMI, "Stop", "done", 2, finish_reason="stop")
    session.finish(QWEN, "Stop", "stop", 2)
    send(QWEN, "UserPromptSubmit", turn="turn2")
    expect(QWEN, "run", 0)
    session.finish(QWEN, "StopFailure", "failed", turn="turn2")
    send(QWEN, "SessionEnd", turn="turn2")
    send(KIMI, "SessionEnd", agent_id=None, turn_id=None)

def exercise_restarts(session, live):
    batch, expect = session.batch, session.expect
    # Start a second turn with the same identifiers. Delayed completion of
    # the first must not leak into the next one. Wait for a *later* operation
    # to appear before asserting the absence of a spurious completion.
    def restart(turn):
        batch((AG, "PreInvocation", dict(invocationNum=0)),
              (CLI, "UserPromptSubmit", dict(turn=turn)),
              (APP, "beforeSubmitPrompt", dict(turn=turn)))
        for client in (AG, CLI, APP):
            expect(client, "run", 0)

    restart("turn2")
    batch((CLI, "UserPromptSubmit", dict(turn="turn1")),
          (APP, "beforeSubmitPrompt", dict(turn="turn1")))
    batch((CLI, "Stop", dict(reason="end_turn")),
          (APP, "stop", dict(status="completed")))
    batch((CLI, "PostToolUse", dict(turn="turn2", toolUseId="t3")),
          (APP, "postToolUse", dict(turn="turn2", tool_use_id="t3")))
    for client in (CLI, APP):
        assert expect(client, "run", 1)["key"] != live[client]["key"]
    session.finish(AG, "Stop", "failed", terminationReason="ERROR", fullyIdle=True)
    session.finish(CLI, "StopFailure", "failed", turn="turn2")
    session.finish(APP, "stop", "failed", turn="turn2", status="error")

    restart("turn3")
    session.finish(AG, "Stop", "stop", terminationReason="USER_CANCELED", fullyIdle=True)
    session.finish(CLI, "StopCancelled", "stop", turn="turn3")
    session.finish(APP, "stop", "stop", turn="turn3", status="aborted")
    batch((CLI, "SessionEnd", dict(turn="turn3")), (APP, "sessionEnd", dict(turn="turn3")))
    session.wait("completed tasks disappear", lambda rows: not rows and session.mailbox.stat().st_size == 0)


def exercise(session):
    live = start_clients(session)
    exercise_operations(session)
    exercise_restarts(session, live)
    assert session.states == {"run", "wait", "done", "failed", "stop"}
    assert set(session.deliveries) == {
        (c, event) for c, entries in session.commands.items() for event in entries
    }
    return sorted(session.states), len(session.deliveries), sum(session.deliveries.values())


def test(exe, root):
    project = root / "Project 测试"
    profile = root / "profile"
    home = root / "empty-codex"
    report = root / "report.json"
    for directory in [project, profile, home / "sessions"]:
        directory.mkdir(parents=True)
    binary = root / ("Glance test" + EXE)
    shutil.copy2(exe, binary)
    app = Glance(binary)
    env = app.environment(home, profile)
    commands = install(binary, project, root, env)
    compile_hosts(commands, root, project, profile)

    observer = dict(env, GLANCE_TEST_PROFILE=str(profile), ISLAND_MEASURE_REPORT=str(report))
    proc = app.start("--measure", "90", env=observer, cwd=project,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        states, registrations, calls = exercise(Session(proc, commands, root, project, profile, env))
        (profile / "finish").touch()
        out, err = proc.communicate(timeout=10)
        assert proc.returncode == 0, err[:300]
        assert PRIVATE.encode() not in out + err
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=8)
    metrics = json.loads(report.read_bytes())
    assert metrics["frames"] > 0 and metrics["live_tasks"] == 0, metrics
    assert not (profile / "glance-events-v1").exists()
    for client, file in CONFIG.items():
        invoke([binary, "--remove-hooks", client, project], env, project)
        assert not (project / file).exists()
    return dict(result="pass", simulated_clients=list(HOSTS), states=states,
                registrations=registrations, hook_processes=calls,
                repeated_tools=True, late_stops=True, rejected_origins=True,
                concurrent_clients=len(HOSTS), frames=metrics["frames"],
                elapsed_ms=metrics["elapsed_ms"])


def main():
    if not __debug__:
        raise SystemExit("Run without Python's -O option to enable assertions")
    with workspace("integration") as temp:
        print(json.dumps(test(Glance(sys.argv[1], strict=True).binary, temp.resolve())))
