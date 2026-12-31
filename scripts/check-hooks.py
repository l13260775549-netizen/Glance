"""Exercise the shipped CLI with isolated projects. Does not call any AI client."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

exe = Path(sys.argv[1]).resolve(strict=True)
paths = {"antigravity": ".agents/hooks.json", "grok": ".grok/hooks/glance.json",
         "grok-desktop": ".cursor/hooks.json"}
cases = {
    "antigravity": {"conversationId": "12345678-1234-4123-9123-123456789abc",
                    "hookEventName": "Stop", "fullyIdle": True, "terminationReason": "NO_TOOL_CALL"},
    "grok": {"sessionId": "session", "workspaceRoot": "/local", "promptId": "turn",
             "hookEventName": "user_prompt_submit"},
    "grok-desktop": {"conversation_id": "desk", "generation_id": "gen",
                     "hook_event_name": "beforeSubmitPrompt", "workspace_roots": [], "cursor_version": "1"},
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
    assert invoke("--version").strip() == b"Glance 0.4.0"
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
            command = entry["hooks"][0]["command"] if name == "grok" else entry["command"]
            if os.name != "nt":
                args = ["/bin/sh", "-c", command]
            elif name == "antigravity":
                args = [os.environ["COMSPEC"], "/d", "/c", command]
                # subprocess's list quoting targets the C runtime, not cmd.exe.
                args = subprocess.list2cmdline(args[:3]) + " " + command
            else:
                args = ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command]
            result = subprocess.run(args, env=env, input=payload, capture_output=True, timeout=8)
            assert result.returncode == 0, (name, result.stderr[:200])
            assert json.loads(result.stdout.decode("utf-8-sig")) == replies[name], name
            assert mailbox.stat().st_size == 0
            for markers in [{}, {"CLAUDECODE": "1"}, {"CLAUDE_CODE_ENTRYPOINT": "cli"}]:
                assert json.loads(invoke("--hook", name, data=payload, **markers)) == replies[name]
                assert mailbox.stat().st_size == 0
            invoke("--remove-hooks", name, project)
            invoke("--remove-hooks", name, project)
            assert not path.exists()
            invoke("--install-hooks", name, project, status=2, CLAUDECODE="1")
            assert not path.exists()
        for client in ["claude-code", "claude", "generic", "qwen"]:
            invoke("--install-hooks", client, project, status=2)
            invoke("--hooks-config", client, status=2)
            invoke("--hook", client, status=2)
        assert not (project / ".claude").exists()
        assert mailbox.stat().st_size == 0
        assert count == 20
    print(json.dumps(dict(result="pass", configurations=len(paths), registrations=count,
                          unknown_clients_rejected=True, claude_code_rejected=True,
                          repeated_install_and_remove=True)))
