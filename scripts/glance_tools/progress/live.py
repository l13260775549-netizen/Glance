"""Integration test. Starts one temporary local window without using any user chats."""
import json
import os
from pathlib import Path
import subprocess
import sys
import time

from ..runtime import Glance, snapshot, workspace
from ..transport import check_denied
from .fixtures import database, thread, turn


def profiles(root, drive):
    yield from root.rglob("progress.json")
    if drive is not None:
        # Wine supplies its own Windows user temp folder despite Unix TMP.
        yield from (drive / "users").glob("*/AppData/Local/Temp/.tmp*/progress.json")


def wait_for(predicate, limit=4):
    start = time.monotonic()
    while time.monotonic() - start <= limit:
        value = predicate()
        if value:
            return value
        time.sleep(.01)
    raise RuntimeError(f"timeout after {limit}s")


def read(path):
    try:
        return json.loads(snapshot(path))
    except FileNotFoundError:
        return None


def add(s, h, now, i):
    s.execute("INSERT INTO threads VALUES(?,?,?,'vscode',0)", (thread(i), 'PRIVATE demo', (now - 60 + i) * 1000))
    h.execute("INSERT INTO thread_turns VALUES(?,?,'inProgress',?,NULL,1)", (thread(i), turn(i), now - 60 + i))
    s.commit()
    h.commit()


def set_stage(history, i, state):
    history.execute("UPDATE thread_turns SET status=? WHERE thread_id=?", (state, thread(i)))
    history.commit()


def burst(h, now, snapshot):
    stamp = (now - 55) * 1000 # all 300 completions occurred four seconds into B
    for seq in range(1, 301):
        h.execute("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)", (thread(1), turn(1), "commandExecution",
                stamp, stamp - 20, stamp, seq, seq, '{"output":"PRIVATE"}'))
        if seq % 10 == 0:
            h.commit()
    h.commit()
    wait_for(lambda: read(snapshot)[1][1] > 1)
    first = read(snapshot)[1][1]
    assert 1 < first <= 5, first
    return first


def verify_plan(h, snapshot, first):
    # Four real steps have priority even when this project has busy siblings.
    fractions = []
    for n, expected in enumerate([25, 50, 75, 99], 1):
        steps = [{"status":"completed" if j < n else "pending", "step":"PRIVATE"} for j in range(4)]
        stamp = int(time.time() * 1000)
        h.execute("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",
                  (thread(0), turn(0), "planUpdate", stamp, stamp, stamp, n, n, json.dumps({"plan":steps})))
        h.commit()
        wait_for(lambda: read(snapshot)[0][1] == expected)
        fractions.append(read(snapshot)[0][1])
    assert read(snapshot)[1][1] == first
    return fractions


def verify_delivery(h, snapshot):
    for i, delivery in enumerate(["async", None], 1):
        stamp = int(time.time() * 1000)
        h.execute("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",
                  (thread(5), turn(5), "agentMessage", stamp, stamp, stamp, i, i,
                   json.dumps({"phase":"final_answer", "delivery":delivery, "text":"PRIVATE"})))
        h.commit()
        if i == 1:
            wait_for(lambda: read(snapshot)[5][1] > 1)
            assert read(snapshot)[5][1] < 98
        else:
            wait_for(lambda: read(snapshot)[5][1] == 98)
            assert read(snapshot)[5][2] == "run"


def verify_completion(h, snapshot):
    set_stage(h, 0, 'completed')
    set_stage(h, 3, 'interrupted')
    set_stage(h, 4, 'failed')
    wait_for(lambda: read(snapshot)[4][2] == "failed")
    rows = read(snapshot)
    assert all(len(r) == 3 for r in rows) and "PRIVATE" not in json.dumps(rows)
    assert rows[0] == ["A", 100, "done"] and rows[3] == ["D", 1, "stop"] and rows[4] == ["E", 1, "failed"]
    assert [r[0] for r in rows if r[1] == 100] == ['A']
    wait_for(lambda: len(read(snapshot)) == 3, 5)
    assert [r[0] for r in read(snapshot)] == ["B", "C", "F"]
    set_stage(h, 5, "completed")
    wait_for(lambda: read(snapshot)[-1] == ["F", 100, "done"])
    assert h.execute('SELECT count(*) FROM thread_items').fetchone()[0] == 306


def measure(app, root, home, s, h, drive):
    def native(path):
        return app.native(path, drive=drive)

    env = app.environment(home, root / "ui", drive=drive, TMPDIR=str(root),
                          TMP=native(root), TEMP=native(root),
                          ISLAND_MEASURE_REPORT=native(root / "profile.json"))
    now = int(time.time())
    add(s, h, now, 0)
    existing = set(profiles(root, drive))
    proc = app.start("--measure", "25" if app.wine else "12", env=env,
                     stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        # --measure creates a fresh profile under the OS temporary directory.
        path = wait_for(lambda: next((f for f in profiles(root, drive)
                                     if f not in existing and read(f)), None), 10)
        isolated = dict(env, ISLAND_CONFIG_DIR=native(path.parent),
                        CODEX_HOME=native(root / "not-the-database"))
        assert read(path) == [["A", 1, "run"]]
        check_denied(app, isolated)
        assert app.run(env=isolated, timeout=4).returncode == 0
        times = []
        for i in range(1, 6):
            add(s, h, now, i)
            start = time.perf_counter()
            wait_for(lambda: len(read(path)) == i + 1)
            times.append(round(1000 * (time.perf_counter() - start), 1))
        set_stage(h, 2, "waitingForApproval")
        wait_for(lambda: read(path)[2][2] == "wait")
        assert read(path)[2] == ["C", 1, "wait"]
        check_denied(app, dict(isolated, CLAUDECODE="1"))
        set_stage(h, 2, "inProgress")
        first = burst(h, now, path)
        fractions = verify_plan(h, path, first)
        verify_delivery(h, path)
        verify_completion(h, path)

        _, err = proc.communicate(timeout=35)
        assert proc.returncode == 0 and not path.is_file(), err[:200]
        stats = read(root / "profile.json")
        assert stats["focus_samples"] > 0 and stats["focus_hits"] == 0, stats
        return dict(result="pass", test="isolated real-window + SQLite + MCP access control",
                    tasks=6, burst_commits=30, burst_events=300, burst_percent=first,
                    steps=fractions + [100], attach_ms=times,
                    states=["run", "wait", "done", "stop", "failed"],
                    checks=["one instance", "non-Codex MCP denied", "Claude Code denied",
                            "privacy", "stable labels", "cleanup"], profile=stats)
    except RuntimeError:
        print("snapshot on timeout:", read(path) if "path" in locals() else None,
              "process:", proc.poll(), file=sys.stderr)
        raise
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=4)


def main():
    app = Glance(sys.argv[1], wine=os.getenv("ISLAND_WINE"))
    drive = (Path(os.environ["WINEPREFIX"]) / "drive_c").resolve() if app.wine else None
    with workspace("live") as root:
        home = root / "codex"
        home.mkdir()
        (root / "ui").mkdir()
        with database(home, live=True) as (state, history):
            print(json.dumps(measure(app, root, home, state, history, drive)))
