"""MCP local transport regression checks. No GUI, user profile, network or model."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

exe = Path(sys.argv[1]).resolve()
count = 1000
rows = [['A',76,'run'],['B',42,'stuck'],['C',89,'run'],['D',31,'wait'],
        ['E',57,'slow'],['F',18,'run']]


def request(i, method, params):
    return json.dumps({"jsonrpc":"2.0","method":method,"id":i,"params":params})


def call(i, args):
    return request(i,"tools/call",{"name":"progress","arguments":args})


def stream(lines, env):
    proc = subprocess.run([exe,"--mcp"],input="\n".join(lines)+"\n",text=True,env=env,
                          check=True,capture_output=True,timeout=20)
    assert not proc.stderr and "PRIVATE" not in proc.stdout
    return [json.loads(line) for line in proc.stdout.splitlines()]


with tempfile.TemporaryDirectory(prefix="glance-transport-") as tmp:
    folder = Path(tmp)
    env = dict(os.environ, ISLAND_CONFIG_DIR=tmp, CODEX_HOME=str(folder/"not-a-profile"))
    snapshot = folder/"progress.json"
    snapshot.write_text(json.dumps(rows))
    init = request("init","initialize",{"protocolVersion":"2025-11-25"})
    first = [init,'{"jsonrpc":"2.0","method":"notifications/initialized"}',
             request("list","tools/list",{})]
    with (folder/"instance.lock").open("w+b") as lock:
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(lock.fileno(),msvcrt.LK_NBLCK,1)
        else:
            import fcntl
            fcntl.flock(lock.fileno(),fcntl.LOCK_EX)
        malformed = ["{", request("bad-tool","tools/call",{"name":"write"}),
                     call("wrong-type",{"id":42}), call("extra",{"other":"PRIVATE"}),
                     request("unknown","unexpected",{})]
        checks = [call(i,{"id":"b"} if i%2 else {}) for i in range(count)]
        t = time.perf_counter()
        answers = stream(first+malformed+checks,env)
        elapsed = round((time.perf_counter()-t)*1000,2)
        assert len(answers)==count+7
        assert answers[0]["id"]=="init" and answers[1]["id"]=="list"
        assert [item["error"]["code"] for item in answers[2:7]]==[-32700,-32602,-32602,-32602,-32601]
        for i,item in enumerate(answers[7:]):
            assert item["id"]==i
            result=json.loads(item["result"]["content"][0]["text"])
            assert result==([rows[1]] if i%2 else rows)
        assert json.loads(snapshot.read_text())==rows
    stale = stream(first+[call("after",{})],env)[-1]["result"]
    assert stale["isError"] and stale["content"][0]["text"]=="offline"
    print(json.dumps(dict(valid=count,invalid=5,stale_rejected=True, elapsed_with_startup_ms=elapsed)))
