"""MCP input fixtures and checks for rejected non-Codex connections."""
import json
import os
import sys

from .runtime import Glance, instance_lock, workspace


def mcp_input(*, include_list=False, extra_id=None):
    params = {"protocolVersion": "2025-11-25"}
    if include_list:
        params["clientInfo"] = {"name": "qa", "version": "1.0.0"}

    def request(i, method, body):
        # Preserve the original load, live and stdio fixtures byte for byte.
        if extra_id is not None:
            return json.dumps({"jsonrpc": "2.0", "id": i, "method": method, "params": body})
        if not include_list and method == "initialize":
            return json.dumps({"jsonrpc": "2.0", "method": method, "params": body, "id": i})
        return json.dumps({"jsonrpc": "2.0", "method": method, "id": i, "params": body})

    initialized = {"jsonrpc": "2.0", "method": "notifications/initialized"}
    lines = [
        request("init" if include_list else 1, "initialize", params),
        json.dumps(initialized, separators=(",", ":")) if include_list or extra_id is not None
        else json.dumps(initialized),
    ]
    if include_list:
        lines.append(request("list", "tools/list", {}))
    lines.append(request("call" if include_list else 2, "tools/call",
                         {"name": "progress", "arguments": {}}))
    if extra_id is not None:
        lines.append(request(3, "tools/call", {"name": "progress", "arguments": {"id": extra_id}}))
    return ("\n".join(lines) + "\n").encode()


def check_denied(app, env, option="--mcp", *, timeout=8, include_list=False,
                 extra_id=None, forbidden=b"11111111"):
    stream = mcp_input(include_list=include_list, extra_id=extra_id)
    proc = app.run(option, input=stream, env=env, capture_output=True, timeout=timeout)
    assert proc.returncode == 2 and proc.stdout == b"", (option, proc.returncode)
    assert b"PRIVATE" not in proc.stderr and forbidden not in proc.stderr


def verify(app, folder):
    rows = [["A", 76, "run"], ["B", 42, "stuck"], ["C", 89, "run"],
            ["D", 31, "wait"], ["E", 57, "slow"], ["F", 18, "run"]]
    native = app.native(folder)
    env = dict(os.environ, ISLAND_CONFIG_DIR=native, CODEX_HOME=native + "/not-a-profile")
    claude = dict(env, CLAUDECODE="1")
    path = folder / "progress.json"
    path.write_text(json.dumps(rows), encoding="utf-8")

    def denied(environment, option="--mcp"):
        check_denied(app, environment, option, timeout=20, include_list=True, forbidden=b"stuck")

    with instance_lock(folder):
        denied(env)
        denied(claude)
        denied(claude, "--probe")
        denied(claude, "--mcp-config")
    denied(env)
    denied(claude)
    assert json.loads(path.read_bytes()) == rows
    return dict(result="pass", non_codex_denied=True, claude_code_denied=True,
                stale_rejected=True, snapshot_unchanged=True)


def main():
    app = Glance(sys.argv[1], wine=os.getenv("ISLAND_WINE"))
    with workspace("transport") as folder:
        print(json.dumps(verify(app, folder)))
