"""Large synthetic, read-only test for the built executable. No user data or GUI."""
import hashlib
import json
import os
import statistics
import sys
import time

from ..runtime import Glance, workspace
from ..transport import check_denied
from .fixtures import database, paths, thread, turn

size, events = 48, 250


def digest(files):
    return [hashlib.sha256(p.read_bytes()).hexdigest() for p in files]


def simulate(folder):
    now = int(time.time())
    with database(folder, load=True) as (state, history):
        for i in range(size):
            sid, tid = thread(i), turn(i)
            idle = (210 if i == 0 else 115 if i == 1 else 3)
            latest = (now - idle) * 1000
            state.execute("INSERT INTO threads VALUES(?,?,?,?)", (sid, "PRIVATE TITLE", latest, "vscode"))
            status = "waitingForApproval" if i == 2 else "inProgress"
            history.execute("INSERT INTO thread_turns VALUES(?,?,?,?,NULL,1)", (sid, tid, status, now - 600 + i))
            history.executemany("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)", (
                (sid, tid, "commandExecution", end - 990, end - 990, end, j, j, '{"output":"PRIVATE CONTENT"}')
                for j in range(events) for end in [latest - (events - 1 - j) * 1000]))
        state.commit()
        history.commit()
    return paths(folder)


def measure(app, folder):
    files = simulate(folder)
    env = app.environment(folder, folder / "preferences")
    before = digest(files)
    samples = []
    for _ in range(3 if app.wine else 12):
        result = app.probe(env, timeout=12, forbidden=(b"PRIVATE", b"11111111"))
        tasks = result["tasks"]
        assert len(tasks) == size and all(t[3] == events for t in tasks)
        assert all(1 <= t[1] <= 99 for t in tasks)
        assert [t[2] for t in tasks[:4]] == ["stuck", "slow", "wait", "run"]
        assert tasks[26][0] == 'AA'
        samples.append(result["read_us"])
    check_denied(app, env, timeout=15, extra_id="AA")
    assert before == digest(files)
    return dict(result="pass", tasks=size, events=size * events, samples=len(samples),
                first_states=[x[2] for x in tasks[:4]], non_codex_mcp_denied=True,
                original_databases_unchanged=True,
                median_ms=statistics.median(samples) / 1000, maximum_ms=max(samples) / 1000)


def main():
    app = Glance(sys.argv[1], wine=os.getenv("ISLAND_WINE"))
    with workspace("volume") as folder:
        print(json.dumps(measure(app, folder)))
