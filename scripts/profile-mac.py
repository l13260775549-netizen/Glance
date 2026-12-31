"""Profile only the test application via ps. Do not read task names or machine-wide process data."""
import json,statistics,subprocess,sys,time
from pathlib import Path
binary=str(Path(sys.argv[1]).resolve())
seconds=int(sys.argv[2]) if len(sys.argv)>2 else 12
p=subprocess.Popen([binary,'--measure',str(seconds)],stdout=subprocess.PIPE,text=True)
samples=[]
while p.poll() is None:
    time.sleep(.75)
    if p.poll() is not None:break
    output=subprocess.run(['ps','-p',str(p.pid),'-o','rss=,%cpu='],capture_output=True,text=True)
    if output.returncode==0 and output.stdout.strip():
        size,cpu=map(float,output.stdout.split())
        samples.append((size/1024,cpu))
if p.returncode:raise SystemExit(p.returncode)
health=json.loads(p.stdout.read())
if samples:
    health.update(samples=len(samples),median_rss_MiB=round(statistics.median(t[0] for t in samples),2),
        peak_rss_MiB=round(max(t[0] for t in samples),2),median_pct_cpu=statistics.median(t[1] for t in samples))
print(json.dumps(health,ensure_ascii=False))
