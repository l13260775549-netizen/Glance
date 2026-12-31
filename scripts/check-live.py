"""Integration test. Starts one temporary local window without using any user chats."""
from pathlib import Path
import os,sys,json,sqlite3,tempfile,subprocess,time
binary=str(Path(sys.argv[1]).resolve())
wine=os.getenv('ISLAND_WINE')
command=[wine,binary] if wine else [binary]
drive=(Path(os.environ["WINEPREFIX"])/"drive_c").resolve() if wine else None
def native_path(p):
    if not wine:return str(p)
    path=Path(p).resolve()
    if path.is_relative_to(drive):
        return "C:\\"+str(path.relative_to(drive)).replace('/','\\')
    return "Z:"+str(path).replace('/','\\')
def profiles(root):
    yield from root.rglob("progress.json")
    # Wine supplies its own Windows user temp folder despite Unix TMP.
    if wine:
        yield from (drive/"users").glob("*/AppData/Local/Temp/.tmp*/progress.json")
def wait_for(f,limit=4):
    start=time.monotonic()
    while time.monotonic()-start<=limit:
        v=f()
        if v:return v
        time.sleep(.01)
    raise RuntimeError(f"timeout after {limit}s")
def thread(i):return f"11111111-1111-4111-8111-{i:012}"
def turn(i):return f"22222222-2222-4222-8222-{i:012}"
def read(p):
    if os.name != 'nt':
        return json.loads(p.read_bytes()) if p.is_file() else None
    # The overlay atomically replaces progress.json. A Python open() on
    # Windows can deny deletion during that move and lose the next snapshot.
    import _winapi as win
    try:
        handle=win.CreateFile(str(p),win.GENERIC_READ,7,0,win.OPEN_EXISTING,0,0) # share read/write/delete
    except FileNotFoundError:
        return None
    try:
        return json.loads(win.ReadFile(handle,65536)[0])
    finally:
        win.CloseHandle(handle)
def check_denied(env):
    requests=[{"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2025-11-25"},"id":1},
              {"jsonrpc":"2.0","method":"notifications/initialized"},
              {"jsonrpc":"2.0","method":"tools/call","id":2,"params":{"name":"progress","arguments":{}}}]
    stream="".join(json.dumps(r)+"\n" for r in requests).encode()
    answer=subprocess.run(command+['--mcp'],input=stream,env=env,capture_output=True,timeout=8)
    assert answer.returncode==2 and answer.stdout==b"",answer.returncode
    assert b"PRIVATE" not in answer.stderr and b"11111111" not in answer.stderr
with tempfile.TemporaryDirectory(prefix="glance-live-") as d:
    root=Path(d);home=root/'codex';home.mkdir();profile=root/'ui';profile.mkdir()
    env=dict(os.environ,TMPDIR=d,TMP=native_path(d),TEMP=native_path(d),CODEX_HOME=native_path(home),
             ISLAND_CONFIG_DIR=native_path(profile),ISLAND_MEASURE_REPORT=native_path(root/'profile.json'))
    s=sqlite3.connect(home/'state_5.sqlite');h=sqlite3.connect(home/'thread_history_1.sqlite')
    s.executescript("""PRAGMA journal_mode=WAL;
        CREATE TABLE threads(id TEXT PRIMARY KEY,name TEXT,updated_at_ms INTEGER,source TEXT,archived INTEGER DEFAULT 0);
        CREATE INDEX recency ON threads(updated_at_ms);""")
    h.executescript("""PRAGMA journal_mode=WAL;
        CREATE TABLE thread_turns(thread_id TEXT,turn_id TEXT,status TEXT,started_at INTEGER,duration_ms INTEGER,rollout_ordinal INTEGER);
        CREATE UNIQUE INDEX idturn ON thread_turns(thread_id,rollout_ordinal);
        CREATE TABLE thread_items(thread_id TEXT,turn_id TEXT,item_type TEXT,created_at_ms INTEGER,started_at_ms INTEGER,
            completed_at_ms INTEGER,rollout_ordinal INTEGER,updated_at_ordinal INTEGER,item_json TEXT);
        CREATE INDEX items ON thread_items(thread_id,turn_id,updated_at_ordinal);""")
    now=int(time.time())
    def add(i):
        s.execute("INSERT INTO threads VALUES(?,?,?,'vscode',0)",(thread(i),'PRIVATE demo',(now-60+i)*1000))
        h.execute("INSERT INTO thread_turns VALUES(?,?,'inProgress',?,NULL,1)",(thread(i),turn(i),now-60+i))
        s.commit();h.commit()
    def stage(i,state):
        h.execute("UPDATE thread_turns SET status=? WHERE thread_id=?",(state,thread(i)));h.commit()
    add(0)
    existing=set(profiles(root))
    p=subprocess.Popen(command+['--measure','25' if wine else '12'],env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    try:
        # --measure always creates a fresh profile under the OS temporary directory.
        snapshot=wait_for(lambda:next((f for f in profiles(root) if f not in existing and read(f)),None),10)
        isolated=dict(env,ISLAND_CONFIG_DIR=native_path(snapshot.parent),CODEX_HOME=native_path(root/'not-the-database'))
        assert read(snapshot)==[["A",1,"run"]]
        check_denied(isolated)
        assert subprocess.run(command,env=isolated,timeout=4).returncode==0
        times=[]
        for i in range(1,6):
            add(i);t=time.perf_counter()
            wait_for(lambda:len(read(snapshot))==i+1)
            times.append(round(1000*(time.perf_counter()-t),1))
        stage(2,"waitingForApproval")
        wait_for(lambda:read(snapshot)[2][2]=="wait")
        assert read(snapshot)[2]==["C",1,"wait"]
        check_denied(dict(isolated,CLAUDECODE="1"))
        stage(2,"inProgress")
        stamp=(now-55)*1000 # all 300 completions occurred four seconds into B
        for seq in range(1,301):
            h.execute("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",(thread(1),turn(1),"commandExecution",
                    stamp,stamp-20,stamp,seq,seq,'{"output":"PRIVATE"}'))
            if seq%10==0:h.commit()
        h.commit()
        wait_for(lambda:read(snapshot)[1][1]>1)
        first=read(snapshot)[1][1]
        assert 1<first<=5, first
        # Four real steps have priority even when this project has busy siblings.
        fractions=[]
        for n,expected in enumerate([25,50,75,99],1):
            steps=[{"status":"completed" if j<n else "pending","step":"PRIVATE"} for j in range(4)]
            stamp=int(time.time()*1000)
            h.execute("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",
                      (thread(0),turn(0),"planUpdate",stamp,stamp,stamp,n,n,json.dumps({"plan":steps})))
            h.commit()
            wait_for(lambda:read(snapshot)[0][1]==expected)
            fractions.append(read(snapshot)[0][1])
        assert read(snapshot)[1][1]==first
        for i,delivery in enumerate(["async",None],1):
            stamp=int(time.time()*1000)
            h.execute("INSERT INTO thread_items VALUES (?,?,?,?,?,?,?,?,?)",
                      (thread(5),turn(5),"agentMessage",stamp,stamp,stamp,i,i,
                       json.dumps({"phase":"final_answer","delivery":delivery,"text":"PRIVATE"})))
            h.commit()
            if i==1:
                wait_for(lambda:read(snapshot)[5][1]>1)
                assert read(snapshot)[5][1]<98
            else:
                wait_for(lambda:read(snapshot)[5][1]==98)
                assert read(snapshot)[5][2]=="run"
        stage(0,'completed');stage(3,'interrupted');stage(4,'failed')
        wait_for(lambda:read(snapshot)[4][2]=="failed")
        rows=read(snapshot)
        assert all(len(r)==3 for r in rows) and "PRIVATE" not in json.dumps(rows)
        assert rows[0]==["A",100,"done"] and rows[3]==["D",1,"stop"] and rows[4]==["E",1,"failed"]
        assert [r[0] for r in rows if r[1]==100]==['A']
        wait_for(lambda:len(read(snapshot))==3,5)
        assert [r[0] for r in read(snapshot)]==["B","C","F"]
        stage(5,"completed")
        wait_for(lambda:read(snapshot)[-1]==["F",100,"done"])
        assert h.execute('SELECT count(*) FROM thread_items').fetchone()[0]==306
        out,err=p.communicate(timeout=35)
        assert p.returncode==0 and not snapshot.is_file(),err[:200]
        stats=read(root/'profile.json')
        assert stats["focus_samples"]>0 and stats["focus_hits"]==0,stats
        print(json.dumps(dict(result="pass",test="isolated real-window + SQLite + MCP access control",
                     tasks=6,burst_commits=30,burst_events=300,burst_percent=first,steps=fractions+[100],attach_ms=times,states=["run","wait","done","stop","failed"],
                     checks=["one instance","non-Codex MCP denied","Claude Code denied","privacy","stable labels","cleanup"],
                     profile=stats)))
    except RuntimeError:
        # Only print the anonymous rows from this test's isolated profile.
        print("snapshot on timeout:", read(snapshot) if 'snapshot' in locals() else None,
              "process:", p.poll(), file=sys.stderr)
        raise
    finally:
        if p.poll() is None:
            p.terminate();p.wait(timeout=4)
        s.close();h.close()
