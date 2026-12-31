"""Offline replay through each supplied Rust executable's real SQLite reader.

Explicit opt-in only. Historical input is read-only. Only anonymous synthetic
timestamps, operation kinds and projected state flags enter the test databases.
No user text, command content, real IDs or model calls. The elapsed fraction is
a pacing proxy, never ground truth about the actual work remaining.
"""
import argparse
from contextlib import closing
import json
from pathlib import Path
import sqlite3

from .replay import STEPS, metrics, replay

TOOLS = {"commandExecution", "mcpToolCall", "dynamicToolCall", "fileChange", "webSearch",
         "imageView", "imageGeneration", "shellCommand", "collabAgentToolCall",
         "subAgentActivity", "toolCall"}


def open_index(root, prefix):
    files = [(int(p.stem[len(prefix):]), p) for p in root.glob(prefix + "*.sqlite")
             if p.stem[len(prefix):].isdigit()]
    if not files:
        raise SystemExit(f"Missing {prefix} index")
    db = sqlite3.connect(max(files)[1].resolve().as_uri() + "?mode=ro", uri=True, timeout=.05)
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
            t0 = start * 1000 if start < 10_000_000_000 else start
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
            events = [(at - t0, kind, done, max(0, (beg or at) - t0), flag)
                      for at, kind, done, beg, flag in rows if at and t0 <= at <= t0 + span
                      and (kind in TOOLS or kind in {"reasoning", "agentMessage"})]
            if events:
                yield span, previous.copy(), events
                previous.append(span)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--home", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--previous", type=Path)
    args = parser.parse_args()
    root = args.home.expanduser()
    with closing(open_index(root, "state_")) as s, closing(open_index(root, "thread_history_")) as h:
        samples = list(histories(s, h))
    if not samples:
        raise SystemExit("No eligible local samples")
    executables = {"current": args.binary.resolve()}
    if args.previous:
        executables["previous"] = args.previous.resolve()
    scores = replay(samples, executables)
    print(json.dumps(dict(proxy="elapsed time share only, no ground truth", turns=len(samples),
                          points=len(samples) * len(STEPS),
                          **{tag:metrics(samples, score) for tag, score in scores.items()}), indent=2))
