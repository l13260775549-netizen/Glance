"""Exercise the shipped CLI with isolated projects. Does not call any AI client."""
import json
import shutil
import subprocess
import sys
import tomllib

from .. import version
from ..runtime import Glance, instance_lock, workspace
from .protocol import CONFIG, QWEN, hook_group, native_command

cases = {
    "antigravity": {"conversationId": "12345678-1234-4123-9123-123456789abc",
                    "hookEventName": "Stop", "fullyIdle": True, "terminationReason": "NO_TOOL_CALL"},
    "grok": {"sessionId": "session", "workspaceRoot": "/local", "promptId": "turn",
             "hookEventName": "user_prompt_submit"},
    "grok-desktop": {"conversation_id": "desk", "generation_id": "gen",
                     "hook_event_name": "beforeSubmitPrompt", "workspace_roots": [], "cursor_version": "1"},
    "qwen": {"session_id":"s1", "hook_event_name":"UserPromptSubmit", "cwd":"/tmp", "permission_mode":"default",
             "timestamp":"2026-12-31T00:00:00Z", "transcript_path":"/tmp/.qwen/session", "prompt_id":"p1"},
}
replies = {"antigravity": {"decision": "stop"}, "grok": {}, "grok-desktop": {"continue": True}}


def check_project(invoke, name, project, mailbox, env):
    path = project / CONFIG[name]
    preview = json.loads(invoke("--hooks-config", name))
    assert not path.exists()
    invoke("--install-hooks", name, project)
    current = path.read_bytes()
    assert json.loads(current) == preview
    invoke("--install-hooks", name, project)
    assert current == path.read_bytes()
    hooks = hook_group(name, preview)
    payload = json.dumps(dict(cases[name], prompt="PRIVATE")).encode()

    # Exercise the generated command, including spaces and a quote in its path.
    entry = next(iter(hooks.values()))[0]
    handler = entry["hooks"][0] if name in {"grok", QWEN} else entry
    args = native_command(name, handler)
    result = subprocess.run(args, env=env, input=payload, capture_output=True, timeout=8)
    assert result.returncode == 0, (name, result.stderr[:200])
    assert (result.stdout == b"" if name == QWEN
            else json.loads(result.stdout.decode("utf-8-sig")) == replies[name]), name
    assert mailbox.stat().st_size == 0
    for markers in [{}, {"CLAUDECODE": "1"}, {"CLAUDE_CODE_ENTRYPOINT": "cli"}]:
        reply = invoke("--hook", name, data=payload, **markers)
        assert reply == b"" if name == QWEN else json.loads(reply) == replies[name]
        assert mailbox.stat().st_size == 0

    invoke("--remove-hooks", name, project)
    invoke("--remove-hooks", name, project)
    assert not path.exists()
    invoke("--install-hooks", name, project, status=2, CLAUDECODE="1")
    assert not path.exists()
    return len(hooks)


def check_preview_and_rejections(invoke, project, mailbox):
    kimi = tomllib.loads(invoke("--hooks-config", "kimi").decode())["hooks"]
    assert len(kimi) == 8 and all(h["command"].endswith(" --hook kimi") for h in kimi)
    for op in ("--install-hooks", "--remove-hooks"):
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
    return len(kimi)


def verify(exe, root):
    project = root / "project 测试"
    project.mkdir()
    binary = root / ("Glance test's" + exe.suffix)
    shutil.copy2(exe, binary)
    app = Glance(binary)
    env = app.environment(root / "offline", root)

    def invoke(*args, data=b"", status=0, **extra):
        result = app.run(*args, env={**env, **extra}, input=data, capture_output=True, timeout=8)
        assert result.returncode == status, (args, result.returncode, result.stderr[:200])
        assert b"PRIVATE" not in result.stdout + result.stderr
        return result.stdout

    assert invoke("--version").strip() == f"Glance {version()}".encode()
    mailbox = root / "glance-events-v1"
    mailbox.touch()
    with instance_lock(root):
        count = sum(check_project(invoke, name, project, mailbox, env) for name in CONFIG)
        kimi = check_preview_and_rejections(invoke, project, mailbox)
        assert count == 27
    return dict(result="pass", configurations=len(CONFIG), registrations=count, kimi_preview=kimi,
                unknown_clients_rejected=True, claude_code_rejected=True,
                repeated_install_and_remove=True)


def main():
    exe = Glance(sys.argv[1], strict=True).binary
    with workspace("hooks") as root:
        print(json.dumps(verify(exe, root)))
