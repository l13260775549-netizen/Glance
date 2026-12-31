"""Offline replay through each supplied Rust executable's real SQLite reader.

Explicit opt-in only. Historical input is read-only. Only anonymous synthetic
timestamps, operation kinds and projected state flags enter the test databases.
No user text, command content, real IDs or model calls. The elapsed fraction is
a pacing proxy, never ground truth about the actual work remaining.
"""
import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import statistics
import subprocess
import tempfile
import time

TOOLS = {"commandExecution", "mcpToolCall", "dynamicToolCall", "fileChange", "webSearch",
         "imageView", "imageGeneration", "shellCommand", "collabAgentToolCall",
         "subAgentActivity", "toolCall"}
STEPS = list(range(5, 100, 5))
FLAGS = ['{}', '{"phase":"final_answer"}', '{"kind":"started"}', '{"status":"completed"}',
         '{"phase":"final_answer","delivery":"async"}', '{"status":"failed"}']


def open_index(root, prefix):
    files = [(int(p.stem[len(prefix):]), p) for p in root.glob(prefix+"*.sqlite")
             if p.stem[len(prefix):].isdigit()]
    if not files:
        raise SystemExit(f"Missing {prefix} index")
    db = sqlite3.connect(max(files)[1].resolve().as_uri()+"?mode=ro", uri=True, timeout=.05)
    db.execute("PRAGMA query_only=ON")
    db.execute("PRAGMA trusted_schema=OFF")
    return db


def histories(state, history):
    ids = state.execute("""SELECT id FROM threads WHERE archived=0 AND source='vscode'
         AND thread_source='user' AND agent_path IS NULL ORDER BY updated_at_ms DESC LIMIT 45""").fetchall()
    for (thread,) in ids:
        turns = history.execute("""SELECT turn_id,started_at,duration_ms FROM thread_turns
            WHERE thread_id=? AND status='completed' AND duration_ms BETWEEN 5000 AND 14400000
            ORDER BY rollout_ordinal DESC LIMIT 10""", (thread,)).fetchall()
        previous = []
        for turn, start, span in reversed(turns):
            if not start:
                continue
            t0 = start*1000 if start < 10_000_000_000 else start
            # Deliberately do not use final_agent_item_id or the next turn as a hint.
            rows = history.execute("""SELECT coalesce(completed_at_ms,started_at_ms,created_at_ms),
                 item_type,completed_at_ms IS NOT NULL, coalesce(started_at_ms,created_at_ms),
                 CASE WHEN item_type in ('agentMessage','fileChange','subAgentActivity') THEN
                  CASE WHEN json_valid(item_json) THEN CASE
                  WHEN item_type='agentMessage' AND json_extract(item_json,'$.phase')='final_answer'
                   THEN CASE WHEN json_extract(item_json,'$.delivery') IS NULL THEN 1 ELSE 4 END
                  WHEN item_type='subAgentActivity' AND json_extract(item_json,'$.kind')!='completed' THEN 2
                  WHEN item_type='fileChange' AND json_extract(item_json,'$.status')='completed' THEN 3
                  WHEN item_type='fileChange' AND json_extract(item_json,'$.status') IN ('failed','cancelled','canceled','interrupted','declined') THEN 5
                  ELSE 0 END ELSE 0 END
                 WHEN item_type IN ('commandExecution','imageGeneration','mcpToolCall','dynamicToolCall') AND octet_length(item_json)<32768 THEN
                  CASE WHEN json_valid(item_json) THEN CASE
                   WHEN json_extract(item_json,'$.status') IN ('failed','cancelled','canceled','interrupted','declined')
                   OR (item_type='commandExecution' AND CAST(json_extract(item_json,'$.exitCode') AS INTEGER) != 0) THEN 5
                  ELSE 0 END ELSE 0 END
                 ELSE 0 END
                 FROM thread_items WHERE thread_id=? AND turn_id=? ORDER BY rollout_ordinal LIMIT 750""",
                 (thread, turn))
            events = [(at-t0, kind, done, max(0,(beg or at)-t0), flag)
                      for at, kind, done, beg, flag in rows if at and t0 <= at <= t0+span
                      and (kind in TOOLS or kind in {"reasoning", "agentMessage"})]
            if events:
                yield span, previous.copy(), events
                previous.append(span)


def replay(data, binaries):
    """Reconstruct each prefix independently. No event after the cutoff is visible."""
    cases = []
    for i, (span, previous, events) in enumerate(data):
        for pct in STEPS + [100, -5, -10, -20]:
            cutoff = span*pct//100 if pct>0 else -1000*pct
            if pct<0 and span < 60_000:
                continue
            prefix = [e for e in events if e[0] <= cutoff]
            cases.append((i, pct, previous, prefix))
    results = {label:[{} for _ in data] for label in binaries}
    with tempfile.TemporaryDirectory(prefix="glance-replay-") as folder:
        env = dict(os.environ, CODEX_HOME=folder, ISLAND_CONFIG_DIR=folder+"/profile")
        with closing(sqlite3.connect(Path(folder)/"state_5.sqlite")) as s, \
             closing(sqlite3.connect(Path(folder)/"thread_history_1.sqlite")) as h:
            s.executescript("""CREATE TABLE threads(id TEXT PRIMARY KEY,name TEXT,
                 updated_at_ms INTEGER,source TEXT,archived INTEGER DEFAULT 0);
                 CREATE INDEX recency ON threads(updated_at_ms);""")
            h.executescript("""CREATE TABLE thread_turns(thread_id TEXT,turn_id TEXT,
                 status TEXT,started_at INTEGER,duration_ms INTEGER,rollout_ordinal INTEGER);
                 CREATE UNIQUE INDEX idturn ON thread_turns(thread_id,rollout_ordinal);
                 CREATE TABLE thread_items(thread_id TEXT,turn_id TEXT,item_type TEXT,created_at_ms INTEGER,
                 started_at_ms INTEGER, completed_at_ms INTEGER,rollout_ordinal INTEGER,
                 updated_at_ordinal INTEGER,item_json TEXT);
                 CREATE INDEX items ON thread_items(thread_id,turn_id,updated_at_ordinal);""")
            for begin in range(0, len(cases), 90):
                batch = cases[begin:begin+90]
                # All fake IDs are sortable in the same order as Ledger's (start, id).
                now = int(time.time()) - 1
                order = []
                s.execute("DELETE FROM threads")
                h.execute("DELETE FROM thread_turns")
                h.execute("DELETE FROM thread_items")
                for j, (i, pct, previous, prefix) in enumerate(batch):
                    sid = f"11111111-1111-4111-8111-{j:012}"
                    tid = f"22222222-2222-4222-8222-{j:012}"
                    dt = max((row[0] for row in prefix),default=0)
                    start = now-(dt+999)//1000
                    order.append((start,sid,i,pct))
                    s.execute("INSERT INTO threads VALUES(?,'Test',?,'vscode',0)",(sid,now*1000))
                    for k, duration in enumerate(previous):
                        h.execute("INSERT INTO thread_turns VALUES(?,?,'completed',?,?,?)",
                                  (sid,str(k),start-86400,duration,k))
                    h.execute("INSERT INTO thread_turns VALUES(?,?,'inProgress',?,NULL,100)",(sid,tid,start))
                    h.executemany("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",
                         ((sid,tid,kind,start*1000+beg,start*1000+beg,start*1000+at if done else None,
                           seq,seq,FLAGS[flag]) for seq,(at,kind,done,beg,flag) in enumerate(prefix)))
                s.commit()
                h.commit()
                for label, exe in binaries.items():
                    report = json.loads(subprocess.check_output([str(exe),"--probe"],env=env,timeout=15))
                    assert len(report["tasks"]) == len(batch) and report["source"] == "sqlite"
                    for (_,_,i,pct), (_,value,_,_) in zip(sorted(order),report["tasks"]):
                        assert 1 <= value < 100
                        results[label][i][pct] = value
    return results


def metrics(data, points):
    def avg(values):
        return round(statistics.mean(values), 1) if values else None

    def group(subset):
        values = []
        for i in subset:
            level, row = 1, {}
            for k in STEPS + [100]:
                # Same per-turn monotonic display rule as the live ledger.
                level = max(level,points[i][k])
                row[k] = level
            values.append(row)
        gaps = [100-row[100] for row in values]
        return dict(count=len(values),
                    mae_pp=avg([abs(v[k]-k) for k in STEPS for v in values]),
                    avg_at_20=avg([v[20] for v in values]),
                    avg_at_50=avg([v[50] for v in values]),
                    avg_at_80=avg([v[80] for v in values]),
                    median_last_gap_pp=statistics.median(gaps) if gaps else None)
    groups = dict(all=group(range(len(data))))
    for tag,low,high in [("under_1m",0,60),("at_least_1m",60,14401),("at_least_5m",300,14401),
                         ("at_least_15m",900,14401)]:
        groups[tag]=group([i for i,d in enumerate(data) if low*1000<=d[0]<high*1000])
    for sec in (5,10,20):
        values=sorted(p[-sec] for p in points if -sec in p)
        if values:
            groups[f"at_{sec}s_for_at_least_1m"]=dict(avg=avg(values),p95=values[(len(values)*95-1)//100])
    return groups


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--home", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--previous", type=Path)
    args = parser.parse_args()
    root = args.home.expanduser()
    with closing(open_index(root,"state_")) as s, closing(open_index(root,"thread_history_")) as h:
        samples = list(histories(s,h))
    if not samples:
        raise SystemExit("No eligible local samples")
    executables = {"current": args.binary.resolve()}
    if args.previous:
        executables["previous"] = args.previous.resolve()
    scores = replay(samples,executables)
    print(json.dumps(dict(proxy="elapsed time share only, no ground truth",turns=len(samples),
                          points=len(samples)*len(STEPS),
                          **{tag:metrics(samples,score) for tag,score in scores.items()}),indent=2))
