"""Profile only the test application via ps. No system-wide process data."""
import json
import statistics
import subprocess
import sys
import time

from .runtime import Glance


def measure(app, seconds):
    process = app.start("--measure", seconds, stdout=subprocess.PIPE, text=True)
    samples = []
    while process.poll() is None:
        time.sleep(.75)
        if process.poll() is not None:
            break
        output = subprocess.run(["ps", "-p", str(process.pid), "-o", "rss=,%cpu="],
                                capture_output=True, text=True)
        if output.returncode == 0 and output.stdout.strip():
            size, cpu = map(float, output.stdout.split())
            samples.append((size / 1024, cpu))
    if process.returncode:
        raise SystemExit(process.returncode)
    health = json.loads(process.stdout.read())
    if samples:
        health.update(samples=len(samples),
                      median_rss_MiB=round(statistics.median(t[0] for t in samples), 2),
                      peak_rss_MiB=round(max(t[0] for t in samples), 2),
                      median_pct_cpu=statistics.median(t[1] for t in samples))
    return health


def main():
    app = Glance(sys.argv[1])
    seconds = int(sys.argv[2]) if len(sys.argv) > 2 else 12
    print(json.dumps(measure(app, seconds), ensure_ascii=False))
