"""Exercise installed hooks through independent local client fixtures.

Usage: python3 scripts/check-integration.py PATH_TO_GLANCE
Requires Python 3.11+, rustc and a native Windows or macOS desktop. No client,
network connection, login, provider API or access to user projects is needed.
"""
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Lock
import time
import tomllib


AG, CLI, APP, KIMI, QWEN = "antigravity", "grok", "grok-desktop", "kimi", "qwen"
# Agents Window still uses the Cursor executable and project metadata.
HOSTS = {AG: "Antigravity", CLI: "grok", APP: "Cursor", KIMI: "kimi", QWEN: "qwen"}
CONFIG = {AG: ".agents/hooks.json", CLI: ".grok/hooks/glance.json",
          APP: ".cursor/hooks.json", QWEN: ".qwen/settings.json"}
EXE = ".exe" if os.name == "nt" else ""
PRIVATE = "PRIVATE-HOOK-CONTENT"
SESSION = "11111111-2222-4333-8444-555555555555"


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
        group = hooks["glance-progress" if client == AG else "hooks"]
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
            assert command.endswith(" --hook " + client)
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
    source = Path(__file__).resolve().parent / "fixtures" / "hook_host.rs"
    runner = root / ("hook-fixture" + EXE)
    subprocess.run(["rustc", "--edition=2021", source, "-o", runner],
                   env=build_env, cwd=root, check=True, timeout=60)
    for host in (*HOSTS.values(), "Claude Code", "unknown-client"):
        shutil.copy2(runner, root / (host + EXE))


def packet(client, event, project, turn, fields):
    """Create synthetic per-client event envelopes and the host-supplied context."""
    cwd = str(project)
    context = {}
    payload = {"prompt": PRIVATE, "tool_output": PRIVATE}
    if client == AG:
        payload.update(hookEventName=event, conversationId=SESSION,
                       rootConversationId=SESSION, workspacePaths=[cwd])
    elif client == CLI:
        payload.update(hookEventName=event, workspaceRoot=cwd, sessionId=SESSION, promptId=turn)
        context.update(GROK_SESSION_ID=SESSION, GROK_HOOK_EVENT=event, CLAUDE_PROJECT_DIR=cwd)
    elif client == APP:
        payload.update(hook_event_name=event, conversation_id=SESSION, generation_id=turn,
                       workspace_roots=[cwd], cursor_version="1.0.0")
        context.update(CURSOR_VERSION="1.0.0", CURSOR_PROJECT_DIR=cwd, CLAUDE_PROJECT_DIR=cwd)
    elif client == KIMI:
        payload.update(hook_event_name=event, session_id=SESSION, client_type="kimi_code_cli",
                       agent_id="main", turn_id=1, cwd=cwd, origin_kind="user")
    elif client == QWEN:
        context.update(QWEN_PROJECT_DIR=cwd, GEMINI_PROJECT_DIR=cwd, CLAUDE_PROJECT_DIR=cwd)
        payload.update(hook_event_name=event, session_id=SESSION, cwd=cwd, prompt_id=turn,
                       timestamp="2026-12-31T00:00:00.000Z", permission_mode="default",
                       transcript_path=str(project / ".qwen" / "projects" / "chats" / "s1.jsonl"))
    payload.update(fields)
    return json.dumps(payload).encode(), context


def snapshot(file):
    """Allow atomic replacement while observing the desktop on Windows."""
    if os.name != "nt":
        return file.read_bytes()
    import _winapi as win
    handle = win.CreateFile(str(file), win.GENERIC_READ, 7, 0, win.OPEN_EXISTING, 0, 0)
    try:
        return win.ReadFile(handle, 65536)[0]
    finally:
        win.CloseHandle(handle)


def exercise(proc, commands, root, project, profile, env):
    mailbox = profile / "glance-events-v1"
    seen = []
    states = set()
    deliveries = Counter()
    lock = Lock()

    def wait(label, predicate, limit=10):
        deadline = time.monotonic() + limit
        while time.monotonic() < deadline:
            if proc.poll() is not None:
                raise RuntimeError(f"Window exited early ({proc.returncode}) at {label}")
            try:
                data = snapshot(profile / "hook-state.json")
                assert PRIVATE.encode() not in data and SESSION.encode() not in data
                rows = json.loads(data)
                seen[:] = rows
                live = {row["source"]: row for row in rows}
                assert len(live) == len(rows), ("duplicate session or rejected host", rows)
                for row in rows:
                    assert row["percent"] == (100 if row["status"] == "done" else None), row
                if predicate(live):
                    states.update(r["status"] for r in rows)
                    return live
            except (FileNotFoundError, PermissionError, json.JSONDecodeError):
                pass
            time.sleep(0.025)
        raise AssertionError((label, "timeout", seen))

    def expect(client, status, work=None):
        def ready(rows):
            task = rows.get(client)
            return task and task["status"] == status and (work is None or task["work"] == work)
        return wait((client, status, work), ready)[client]

    def send(client, event, *, turn="turn1", host=None, markers=None, **fields):
        assert event in commands[client], (client, event)
        payload, context = packet(client, event, project, turn, fields)
        name = host or HOSTS[client]
        out = invoke([root / (name + EXE), client], {**env, **context, **(markers or {})},
                     project, payload)
        if client in (KIMI, QWEN):
            assert not out.strip(), (client, event)
        else:
            expected = {(AG, "Stop"): {"decision": "stop"},
                        (APP, "beforeSubmitPrompt"): {"continue": True}}
            assert json.loads(out.decode("utf-8-sig")) == expected.get((client, event), {})
        with lock:
            deliveries[client, event] += 1

    def batch(*items):
        # Each delivery launches an independent executable and shell.
        with ThreadPoolExecutor(max_workers=6) as pool:
            futures = [pool.submit(send, client, event, **options)
                       for client, event, options in items]
            for future in futures:
                future.result()

    deadline = time.monotonic() + 10
    while not mailbox.is_file():
        if proc.poll() is not None or time.monotonic() > deadline:
            raise RuntimeError("Native window failed to open the isolated mailbox")
        time.sleep(0.025)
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
    live = wait("parallel clients", lambda rows: set(rows) == set(HOSTS))
    assert all(r["status"] == "run" and r["work"] == 0 for r in live.values())
    assert len({r["key"] for r in live.values()}) == len(HOSTS)
    assert first[CLI]["key"] != live[CLI]["key"]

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
    send(AG, "Stop", terminationReason="NO_TOOL_CALL", fullyIdle=True)
    expect(AG, "done", 9)
    send(CLI, "Stop", reason="end_turn")
    expect(CLI, "done", 2)
    send(APP, "stop", status="completed")
    expect(APP, "done", 2)
    send(KIMI, "Stop", finish_reason="stop")
    expect(KIMI, "done", 2)
    send(QWEN, "Stop")
    expect(QWEN, "stop", 2)
    send(QWEN, "UserPromptSubmit", turn="turn2")
    expect(QWEN, "run", 0)
    send(QWEN, "StopFailure", turn="turn2")
    expect(QWEN, "failed")
    send(QWEN, "SessionEnd", turn="turn2")
    send(KIMI, "SessionEnd", agent_id=None, turn_id=None)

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
    send(AG, "Stop", terminationReason="ERROR", fullyIdle=True)
    expect(AG, "failed")
    send(CLI, "StopFailure", turn="turn2")
    expect(CLI, "failed")
    send(APP, "stop", turn="turn2", status="error")
    expect(APP, "failed")

    restart("turn3")
    send(AG, "Stop", terminationReason="USER_CANCELED", fullyIdle=True)
    expect(AG, "stop")
    send(CLI, "StopCancelled", turn="turn3")
    expect(CLI, "stop")
    send(APP, "stop", turn="turn3", status="aborted")
    expect(APP, "stop")
    batch((CLI, "SessionEnd", dict(turn="turn3")), (APP, "sessionEnd", dict(turn="turn3")))
    wait("completed tasks disappear", lambda rows: not rows and mailbox.stat().st_size == 0)
    assert states == {"run", "wait", "done", "failed", "stop"}
    assert set(deliveries) == {(c, event) for c, entries in commands.items() for event in entries}
    return sorted(states), len(deliveries), sum(deliveries.values())


def test(exe, root):
    project = root / "Project 测试"
    profile = root / "profile"
    home = root / "empty-codex"
    report = root / "report.json"
    for directory in [project, profile, home / "sessions"]:
        directory.mkdir(parents=True)
    env = dict(os.environ, CODEX_HOME=str(home), ISLAND_CONFIG_DIR=str(profile))
    binary = root / ("Glance test" + EXE)
    shutil.copy2(exe, binary)
    commands = install(binary, project, root, env)
    compile_hosts(commands, root, project, profile)

    observer = dict(env, GLANCE_TEST_PROFILE=str(profile), ISLAND_MEASURE_REPORT=str(report))
    proc = subprocess.Popen([binary, "--measure", "90"], env=observer, cwd=project,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        states, registrations, calls = exercise(proc, commands, root, project, profile, env)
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
    print(json.dumps(dict(result="pass", simulated_clients=list(HOSTS), states=states,
                          registrations=registrations, hook_processes=calls,
                          repeated_tools=True, late_stops=True, rejected_origins=True,
                          concurrent_clients=len(HOSTS), frames=metrics["frames"],
                          elapsed_ms=metrics["elapsed_ms"])))


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without Python's -O option to enable assertions")
    with TemporaryDirectory(prefix="glance-integration-") as temp:
        test(Path(sys.argv[1]).resolve(strict=True), Path(temp).resolve())
