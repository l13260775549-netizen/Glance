"""Large synthetic, read-only test for the built executable. No user data or GUI."""
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time

binary = Path(sys.argv[1]).resolve()
wine = os.getenv("ISLAND_WINE")
command = [wine, str(binary)] if wine else [str(binary)]
size, events = 48, 250
now = int(time.time())


def native(p):
    return "Z:"+str(p.resolve()).replace("/", "\\") if wine else str(p)


def digest(files):
    return [hashlib.sha256(p.read_bytes()).hexdigest() for p in files]


def simulate(folder):
    s, h = folder/"state_5.sqlite", folder/"thread_history_1.sqlite"
    state, history = sqlite3.connect(s), sqlite3.connect(h)
    state.execute("CREATE TABLE threads(id TEXT PRIMARY KEY,name TEXT,updated_at_ms INTEGER,source TEXT)")
    history.executescript("""
        CREATE TABLE thread_turns(thread_id TEXT, turn_id TEXT, status TEXT, started_at INTEGER,
            duration_ms INTEGER, rollout_ordinal INTEGER);
        CREATE UNIQUE INDEX turns ON thread_turns(thread_id,rollout_ordinal);
        CREATE TABLE thread_items(thread_id TEXT,turn_id TEXT,item_type TEXT,created_at_ms INTEGER,
            started_at_ms INTEGER, completed_at_ms INTEGER, rollout_ordinal INTEGER, updated_at_ordinal INTEGER,
            item_json TEXT);
        CREATE UNIQUE INDEX items ON thread_items(thread_id,turn_id,updated_at_ordinal);
    """)
    for i in range(size):
        sid = f"11111111-1111-4111-8111-{i:012}"
        tid = f"22222222-2222-4222-8222-{i:012}"
        idle = (210 if i == 0 else 115 if i == 1 else 3)
        latest = (now-idle)*1000
        state.execute("INSERT INTO threads VALUES(?,?,?,?)", (sid,"PRIVATE TITLE",latest,"vscode"))
        status = "waitingForApproval" if i == 2 else "inProgress"
        history.execute("INSERT INTO thread_turns VALUES(?,?,?,?,NULL,1)", (sid,tid,status,now-600+i))
        history.executemany("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)", (
            (sid,tid,"commandExecution",end-990,end-990,end,j,j,'{"output":"PRIVATE CONTENT"}')
            for j in range(events) for end in [latest-(events-1-j)*1000]))
    state.commit()
    history.commit()
    state.close()
    history.close()
    return s, h


def request(msg, method, params):
    return json.dumps(dict(jsonrpc='2.0',id=msg,method=method,params=params))+"\n"


with tempfile.TemporaryDirectory(prefix="glance-volume-") as tmp:
    folder = Path(tmp)
    files = simulate(folder)
    env = dict(os.environ, CODEX_HOME=native(folder), ISLAND_CONFIG_DIR=native(folder/"preferences"))
    before = digest(files)
    samples = []
    for _ in range(3 if wine else 12):
        data = subprocess.check_output(command+["--probe"],env=env,timeout=12,text=True)
        assert "PRIVATE" not in data and "11111111" not in data
        result = json.loads(data)
        tasks = result["tasks"]
        assert len(tasks) == size and all(t[3] == events for t in tasks)
        assert all(1 <= t[1] <= 99 for t in tasks)
        assert [t[2] for t in tasks[:4]] == ["stuck","slow","wait","run"]
        assert tasks[26][0] == 'AA'
        samples.append(result["read_us"])
    stream = request(1,"initialize",{"protocolVersion":"2025-11-25"})
    stream += '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
    stream += request(2,"tools/call",{"name":"progress","arguments":{}})
    stream += request(3,"tools/call",{"name":"progress","arguments":{"id":"AA"}})
    answer = subprocess.check_output(command+["--mcp"],input=stream,text=True,env=env,timeout=15)
    assert "PRIVATE" not in answer and "11111111" not in answer
    replies = [json.loads(line) for line in answer.splitlines()]
    assert len(replies) == 3
    batch, single = [json.loads(r["result"]["content"][0]["text"]) for r in replies[1:]]
    assert len(batch) == size and [batch[26]] == single
    assert before == digest(files)
    print(json.dumps(dict(result="pass", tasks=size, events=size*events, samples=len(samples),
                          first_states=[x[2] for x in batch[:4]], filter="AA",
                          original_databases_unchanged=True,
                          median_ms=statistics.median(samples)/1000, maximum_ms=max(samples)/1000)))
