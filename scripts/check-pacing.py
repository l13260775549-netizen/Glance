"""Run the pacing regression on artificial records. No access to real chats."""
import argparse
import json
from pathlib import Path
import runpy

replay = runpy.run_path(str(Path(__file__).with_name("check-estimates.py")))["replay"]
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", type=Path)
parser.add_argument("--previous", type=Path)
args = parser.parse_args()
binaries = {"current": args.binary.resolve()}
if args.previous:
    binaries["previous"] = args.previous.resolve()

# A burst at second 1, then one successfully completed operation every 5 s.
# Repeat the test with parallel events, including a late change at minute 5.
seconds = [1, 5, 10, 20, 30, 60, 120, 300, 360, 420, 600, 900, 1200, 1800]
forks = {"regular": None, "parallel": 0, "late_fork": 300}
cases = []
for fork in forks.values():
    for span in seconds:
        events = [(1000, "commandExecution", 1, 980, 0)] * 300
        for elapsed in range(5, span+1, 5):
            kind = "subAgentActivity" if fork is not None and elapsed > fork else "commandExecution"
            events.append((elapsed*1000, kind, 1, elapsed*1000-150, 0))
        cases.append((span*1000, [], events))

raw = replay(cases, binaries)
result = {"seconds": seconds}
for label, points in raw.items():
    series = [p[100] for p in points]
    n = len(seconds)
    result[label] = {name: series[i*n:(i+1)*n] for i, name in enumerate(forks)}
for name, row in result["current"].items():
    at = dict(zip(seconds, row))
    assert 1 <= at[1] <= 3 and at[10] <= 10 and at[20] < 20, (name, row)
    assert all(x <= y < 98 for x, y in zip(row, row[1:])), (name, row)
    assert at[300] < at[360] < at[420] and at[600] < at[1200], (name, row)
print(json.dumps(result, indent=2))
