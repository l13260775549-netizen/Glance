// Usage: node scripts/check-mcp.cjs /absolute/path/to/glance
// Test anonymous diagnostics with synthetic rollouts, and denied MCP access
// from a non-Codex process. The Rust tests exercise the protocol itself.
const {spawnSync}=require("node:child_process");
const {mkdtempSync, mkdirSync,writeFileSync,appendFileSync,rmSync}=require("node:fs");
const {tmpdir}=require("node:os");
const path=require("node:path");
const assert=require("node:assert/strict");
const root=mkdtempSync(path.join(tmpdir(),"glance-mcp-"));
const t=Date.now()-61000;
const dir=path.join(root,"sessions",...new Date(t).toISOString().slice(0,10).split("-"));
mkdirSync(dir,{recursive:true});
const record=(timestamp,type,payload)=>JSON.stringify({timestamp:new Date(timestamp).toISOString(),type,payload})+"\n";
function make(n){
  const id="11111111-1111-4111-8111-"+n.toString().padStart(12,"0");
  const turn_id="22222222-2222-4222-8222-"+n.toString().padStart(12,"0");
  const file=path.join(dir,"rollout-demo-"+id+".jsonl");
  writeFileSync(file,record(t+n*1000,"session_meta",{id,source:"vscode",thread_source:"user"})+
    record(t+n*1000,"event_msg",{type:"task_started",turn_id})+
    record(t+23000,"response_item",{type:"function_call_output",output:"private content must never be echoed"}));
  return {file,turn_id};
}
function run(){
  const list=[make(1),make(2),make(3)];
  const wine=process.env.ISLAND_WINE;
  const native=p=>wine?"Z:"+path.resolve(p).replaceAll("/","\\"):p;
  const bin=path.resolve(process.argv[2]);
  const env={...process.env,CODEX_HOME:native(root),ISLAND_CONFIG_DIR:native(path.join(root,"glance"))};
  if(wine)assert(process.env.WINEPREFIX, "Use a dedicated Wine prefix");
  function invoke(option,overrides={},input=""){
    const args=wine?[bin,option]:[option];
    const result=spawnSync(wine||bin,args,{input,env:{...env,...overrides},encoding:"utf8",timeout:15000});
    if(result.error)throw result.error;
    assert.doesNotMatch(result.stdout+result.stderr,/private|11111111|22222222/i);
    return result;
  }
  function read(){
    const result=invoke("--probe");
    assert.equal(result.status,0);
    const data=JSON.parse(result.stdout).tasks;
    for (const entry of data) {
      assert.equal(entry.length,4);assert.match(entry[0],/^[A-Z]$/);
      assert.ok(entry[1]>0 && entry[1]<=100);
      assert.match(entry[2],/^(run|slow|stuck|wait|sync|done|failed|stop)$/);
      assert.ok(Number.isInteger(entry[3]));
    }
    return data;
  }
  assert.equal(read().length,3);
  const input=JSON.stringify({jsonrpc:"2.0",method:"initialize",id:1,params:{protocolVersion:"2025-11-25"}})+"\n";
  for (const caller of [{},{CLAUDECODE:"1"}]){
    const result=invoke("--mcp",caller,input);
    assert.equal(result.status,2);
    assert.equal(result.stdout,"");
  }
  const {file,turn_id}=list[0];
  appendFileSync(file,record(Date.now(),"event_msg",{type:"task_complete",turn_id}));
  assert.equal(read().filter(row=>row[2]==="run").length,2);
  console.log("PASS  synthetic rollouts / refresh / privacy / non-Codex and Claude Code MCP denied");
}
try { run(); } finally { rmSync(root,{recursive:true,force:true}); }
