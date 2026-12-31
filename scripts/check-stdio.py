"""Verify untrusted callers cannot query a live or stale local snapshot."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

exe = Path(sys.argv[1]).resolve()
wine = os.getenv("ISLAND_WINE")
command = [wine, str(exe)] if wine else [str(exe)]
rows = [['A',76,'run'],['B',42,'stuck'],['C',89,'run'],['D',31,'wait'],
        ['E',57,'slow'],['F',18,'run']]


def request(i, method, params):
    return json.dumps({"jsonrpc":"2.0","method":method,"id":i,"params":params})


def denied(env, option="--mcp"):
    lines = [
        request("init","initialize",{"protocolVersion":"2025-11-25",
                                     "clientInfo":{"name":"qa","version":"1.0.0"}}),
        '{"jsonrpc":"2.0","method":"notifications/initialized"}',
        request("list","tools/list",{}),
        request("call","tools/call",{"name":"progress","arguments":{}}),
    ]
    proc = subprocess.run(command+[option],input=("\n".join(lines)+"\n").encode(),env=env,
                          capture_output=True,timeout=20)
    assert proc.returncode == 2 and proc.stdout == b"", (option, proc.returncode)
    assert b"PRIVATE" not in proc.stderr and b"stuck" not in proc.stderr


with tempfile.TemporaryDirectory(prefix="glance-transport-") as tmp:
    folder = Path(tmp)
    native = "Z:"+tmp.replace("/", "\\") if wine else tmp
    env = dict(os.environ, ISLAND_CONFIG_DIR=native, CODEX_HOME=native+"/not-a-profile")
    claude = dict(env, CLAUDECODE="1")
    snapshot = folder/"progress.json"
    snapshot.write_text(json.dumps(rows),encoding="utf-8")
    with (folder/"instance.lock").open("w+b") as lock:
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(lock.fileno(),msvcrt.LK_NBLCK,1)
        else:
            import fcntl
            fcntl.flock(lock.fileno(),fcntl.LOCK_EX)
        denied(env)
        denied(claude)
        denied(claude, "--probe")
        denied(claude, "--mcp-config")
    denied(env)
    denied(claude)
    assert json.loads(snapshot.read_bytes()) == rows
    print(json.dumps(dict(result="pass",non_codex_denied=True,claude_code_denied=True,
                          stale_rejected=True,snapshot_unchanged=True)))
