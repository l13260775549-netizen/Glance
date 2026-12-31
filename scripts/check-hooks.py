"""Exercise the shipped CLI with isolated projects. Does not call any AI client."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tomllib
from tempfile import TemporaryDirectory

exe = Path(sys.argv[1]).resolve(strict=True)
paths = {"antigravity": ".agents/hooks.json", "grok": ".grok/hooks/glance.json",
         "grok-desktop": ".cursor/hooks.json", "qwen": ".qwen/settings.json"}
cases = {
    "antigravity": {"conversationId": "12345678-1234-4123-9123-123456789abc",
                    "hookEventName": "Stop", "fullyIdle": True, "terminationReason": "NO_TOOL_CALL"},
    "grok": {"sessionId": "session", "workspaceRoot": "/local", "promptId": "turn",
             "hookEventName": "user_prompt_submit"},
    "grok-desktop": {"conversation_id": "desk", "generation_id": "gen",
                     "hook_event_name": "beforeSubmitPrompt", "workspace_roots": [], "cursor_version": "1"},
    "qwen": {"session_id":"s1","hook_event_name":"UserPromptSubmit","cwd":"/tmp","permission_mode":"default",
             "timestamp":"2026-12-31T00:00:00Z","transcript_path":"/tmp/.qwen/session","prompt_id":"p1"},
}
replies = {"antigravity": {"decision": "stop"}, "grok": {}, "grok-desktop": {"continue": True}}


def invoke(*args, data=b"", status=0, **extra):
    p = subprocess.run([str(binary), *map(str, args)], env={**env, **extra},
                       input=data, capture_output=True, timeout=8)
    assert p.returncode == status, (args, p.returncode, p.stderr[:200])
    assert b"PRIVATE" not in p.stdout + p.stderr
    return p.stdout


with TemporaryDirectory(prefix="glance-hooks-") as folder:
    root = Path(folder)
    project = root / "project 测试"
    project.mkdir()
    binary = root / ("Glance test's" + exe.suffix)
    shutil.copy2(exe, binary)
    env = dict(os.environ, CODEX_HOME=str(root / "offline"), ISLAND_CONFIG_DIR=str(root))
    assert invoke("--version").strip() == b"Glance 0.4.1"
    mailbox = root / "glance-events-v1"
    mailbox.touch()
    count = 0
    # An unrelated caller with a live-looking profile must not enqueue events.
    with (root / "instance.lock").open("w+b") as lock:
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(lock, fcntl.LOCK_EX)
        for name, file in paths.items():
            preview = json.loads(invoke("--hooks-config", name))
            path = project / file
            assert not path.exists()
            invoke("--install-hooks", name, project)
            current = path.read_bytes()
            assert json.loads(current) == preview
            invoke("--install-hooks", name, project)
            assert current == path.read_bytes()
            hooks = preview["glance-progress" if name == "antigravity" else "hooks"]
            count += len(hooks)
            payload = json.dumps(dict(cases[name], prompt="PRIVATE")).encode()
            # Exercise the exact generated command, including spaces and a
            # single quote in the executable path. The caller remains untrusted.
            entry = next(iter(hooks.values()))[0]
            handler = entry["hooks"][0] if name in {"grok", "qwen"} else entry
            command = handler["command"]
            if name == "qwen":
                args = [command, *handler["args"]]
            elif os.name != "nt":
                args = ["/bin/sh", "-c", command]
            elif name == "antigravity":
                args = [os.environ["COMSPEC"], "/d", "/c", command]
                # subprocess's list quoting targets the C runtime, not cmd.exe.
                args = subprocess.list2cmdline(args[:3]) + " " + command
            else:
                args = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command]
            result = subprocess.run(args, env=env, input=payload, capture_output=True, timeout=8)
            assert result.returncode == 0, (name, result.stderr[:200])
            assert (result.stdout == b"" if name == "qwen" else json.loads(result.stdout.decode("utf-8-sig")) == replies[name]), name
            assert mailbox.stat().st_size == 0
            for markers in [{}, {"CLAUDECODE": "1"}, {"CLAUDE_CODE_ENTRYPOINT": "cli"}]:
                reply = invoke("--hook", name, data=payload, **markers)
                assert reply == b"" if name == "qwen" else json.loads(reply) == replies[name]
                assert mailbox.stat().st_size == 0
            invoke("--remove-hooks", name, project)
            invoke("--remove-hooks", name, project)
            assert not path.exists()
            invoke("--install-hooks", name, project, status=2, CLAUDECODE="1")
            assert not path.exists()
        kimi = tomllib.loads(invoke("--hooks-config", "kimi").decode())["hooks"]
        assert len(kimi) == 8 and all(h["command"].endswith(" --hook kimi") for h in kimi)
        for op in ("--install-hooks","--remove-hooks"):
            invoke(op, "kimi", project, status=2)
        assert not (project / ".kimi-code").exists()
        data = json.dumps(dict(hook_event_name="TurnStarted", agent_id="main", session_id="s1",
                               cwd="/tmp", client_type="kimi_code_cli", turn_id=1)).encode()
        for markers in [{}, {"CLAUDECODE":"1"}]:
            assert invoke("--hook", "kimi", data=data, **markers) == b""
        for client in ["claude-code", "claude", "generic", "qwen-api"]:
            invoke("--install-hooks", client, project, status=2)
            invoke("--hooks-config", client, status=2)
            invoke("--hook", client, status=2)
        assert not (project / ".claude").exists()
        assert mailbox.stat().st_size == 0
        assert count == 27
    print(json.dumps(dict(result="pass", configurations=len(paths), registrations=count, kimi_preview=len(kimi),
                          unknown_clients_rejected=True, claude_code_rejected=True,
                          repeated_install_and_remove=True)))
