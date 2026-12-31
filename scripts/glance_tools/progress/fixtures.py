"""SQLite schemas and deterministic identities used by the Rust reader tests."""
from contextlib import closing, contextmanager
import sqlite3


def thread(i):
    return f"11111111-1111-4111-8111-{i:012}"


def turn(i):
    return f"22222222-2222-4222-8222-{i:012}"


def paths(home):
    return home / "state_5.sqlite", home / "thread_history_1.sqlite"


@contextmanager
def database(home, *, live=False, load=False):
    """The load test uses the legacy threads table without archived and unique items."""
    state_path, history_path = paths(home)
    with closing(sqlite3.connect(state_path)) as state, closing(sqlite3.connect(history_path)) as history:
        if live:
            for conn in (state, history):
                conn.execute("PRAGMA journal_mode=WAL").fetchone()
        archived = "" if load else ", archived INTEGER DEFAULT 0"
        state.execute(f"""CREATE TABLE threads(
                id TEXT PRIMARY KEY, name TEXT, updated_at_ms INTEGER, source TEXT{archived})""")
        if not load:
            state.execute("CREATE INDEX recency ON threads(updated_at_ms)")
        items_index = "UNIQUE" if load else ""
        turn_index = "turns" if load else "idturn"
        history.executescript(f"""
            CREATE TABLE thread_turns(thread_id TEXT, turn_id TEXT, status TEXT, started_at INTEGER,
                duration_ms INTEGER, rollout_ordinal INTEGER);
            CREATE UNIQUE INDEX {turn_index} ON thread_turns(thread_id, rollout_ordinal);
            CREATE TABLE thread_items(thread_id TEXT, turn_id TEXT, item_type TEXT, created_at_ms INTEGER,
                started_at_ms INTEGER, completed_at_ms INTEGER, rollout_ordinal INTEGER,
                updated_at_ordinal INTEGER, item_json TEXT);
            CREATE {items_index} INDEX items ON thread_items(thread_id, turn_id, updated_at_ordinal);
        """)
        yield state, history
