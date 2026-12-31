"""Replay each observed prefix independently using the shipping --probe path."""
import statistics
import time

from ..runtime import Glance, workspace
from .fixtures import database, thread, turn

STEPS = list(range(5, 100, 5))
FLAGS = ['{}', '{"phase":"final_answer"}', '{"kind":"started"}', '{"status":"completed"}',
         '{"phase":"final_answer","delivery":"async"}', '{"status":"failed"}']


def prefixes(data):
    cases = []
    for i, (span, previous, events) in enumerate(data):
        for pct in STEPS + [100, -5, -10, -20]:
            cutoff = span * pct // 100 if pct > 0 else -1000 * pct
            if pct < 0 and span < 60_000:
                continue
            prefix = [e for e in events if e[0] <= cutoff]
            cases.append((i, pct, previous, prefix))
    return cases


def populate(s, h, batch):
    # All fake IDs are sortable in the same order as Ledger's (start, id).
    now = int(time.time()) - 1
    order = []
    s.execute("DELETE FROM threads")
    h.execute("DELETE FROM thread_turns")
    h.execute("DELETE FROM thread_items")
    for j, (i, pct, previous, prefix) in enumerate(batch):
        sid, tid = thread(j), turn(j)
        dt = max((row[0] for row in prefix), default=0)
        start = now - (dt + 999) // 1000
        order.append((start, sid, i, pct))
        s.execute("INSERT INTO threads VALUES(?,'Test',?,'vscode',0)", (sid, now * 1000))
        for k, duration in enumerate(previous):
            h.execute("INSERT INTO thread_turns VALUES(?,?,'completed',?,?,?)",
                      (sid, str(k), start - 86400, duration, k))
        h.execute("INSERT INTO thread_turns VALUES(?,?,'inProgress',?,NULL,100)", (sid, tid, start))
        h.executemany("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",
             ((sid, tid, kind, start * 1000 + beg, start * 1000 + beg, start * 1000 + at if done else None,
               seq, seq, FLAGS[flag]) for seq, (at, kind, done, beg, flag) in enumerate(prefix)))
    s.commit()
    h.commit()
    return sorted(order)


def replay(data, binaries):
    """Reconstruct each prefix independently. No event after the cutoff is visible."""
    cases = prefixes(data)
    results = {label: [{} for _ in data] for label in binaries}
    apps = {label: Glance(path) for label, path in binaries.items()}
    with workspace("replay") as folder, database(folder) as (state, history):
        for begin in range(0, len(cases), 90):
            batch = cases[begin:begin + 90]
            order = populate(state, history, batch)
            for label, app in apps.items():
                report = app.probe(app.environment(folder, folder / "profile"), timeout=15)
                assert len(report["tasks"]) == len(batch) and report["source"] == "sqlite"
                for (_, _, i, pct), (_, value, _, _) in zip(order, report["tasks"]):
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
                level = max(level, points[i][k])
                row[k] = level
            values.append(row)
        gaps = [100 - row[100] for row in values]
        return dict(count=len(values),
                    mae_pp=avg([abs(v[k] - k) for k in STEPS for v in values]),
                    avg_at_20=avg([v[20] for v in values]),
                    avg_at_50=avg([v[50] for v in values]),
                    avg_at_80=avg([v[80] for v in values]),
                    median_last_gap_pp=statistics.median(gaps) if gaps else None)
    groups = dict(all=group(range(len(data))))
    for tag, low, high in [("under_1m", 0, 60), ("at_least_1m", 60, 14401), ("at_least_5m", 300, 14401),
                         ("at_least_15m", 900, 14401)]:
        groups[tag] = group([i for i, d in enumerate(data) if low * 1000 <= d[0] < high * 1000])
    for sec in (5, 10, 20):
        values = sorted(p[-sec] for p in points if -sec in p)
        if values:
            groups[f"at_{sec}s_for_at_least_1m"] = dict(avg=avg(values), p95=values[(len(values) * 95 - 1) // 100])
    return groups
