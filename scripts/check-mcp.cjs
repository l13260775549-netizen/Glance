// Usage: node scripts/check-mcp.cjs /absolute/path/to/glance
// Only synthetic records are passed to the local stdio client.
const {Client}=require("@modelcontextprotocol/sdk/client/index.js");
const {StdioClientTransport}=require("@modelcontextprotocol/sdk/client/stdio.js");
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
async function run(){
  const list=[make(1),make(2),make(3)];
  const wine=process.env.ISLAND_WINE;
  const native=p=>wine?"Z:"+path.resolve(p).replaceAll("/","\\"):p;
  const bin=path.resolve(process.argv[2]);
  const env={CODEX_HOME:native(root),ISLAND_CONFIG_DIR:native(path.join(root,"glance"))};
  if(wine){
    assert(process.env.WINEPREFIX, "Use a dedicated Wine prefix");
    for(const key of ["WINEPREFIX","WINEDEBUG","WINEARCH","WINEDLLOVERRIDES","HOME","PATH","XDG_CACHE_HOME","XDG_CONFIG_HOME","XDG_DATA_HOME"]){
      if(process.env[key])env[key]=process.env[key];
    }
  }
  const transport=new StdioClientTransport({command:wine||bin,args:wine?[bin,"--mcp"]:["--mcp"],env});
  const c=new Client({name:"qa",version:"1.0.0"});
  const read=async(args={})=>{
    const result=await c.callTool({name:"progress",arguments:args});
    assert.equal(result.content.length,1);
    assert.equal(result.content[0].type,"text");
    assert.ok(!result.isError);
    const data=JSON.parse(result.content[0].text);
    for (const entry of data) {
      assert.equal(entry.length,3);assert.match(entry[0],/^[A-Z]$/);
      assert.ok(entry[1]>0 && entry[1]<=100);
      assert.match(entry[2],/^(run|slow|stuck|wait|sync|done|failed|stop)$/)
    }
    assert.ok(!JSON.stringify(result).includes("private"));return data;
  }
  try{
    await c.connect(transport);
    assert.equal(c.getServerVersion().name,"Glance");
    await c.ping();
    assert.deepEqual((await c.listTools()).tools.map(x=>x.name),["progress"]);
    const all=await read();assert.equal(all.length,3);
    assert.deepEqual(await read({id:"B"}),[all[1]]);
    const {file,turn_id}=list[0];
    appendFileSync(file,record(Date.now(),"event_msg",{type:"task_complete",turn_id}));
    const after=await read();assert.equal(after.filter(row=>row[2]==="run").length,2);
    assert.deepEqual(await read({id:"B"}),[all[1]]);
    assert.equal((await read({id:"Z"})).length,0);
    console.log("PASS  official MCP client / initialize / ping / tools / batch / filter / refresh / privacy");
  }finally{
    await c.close();rmSync(root,{recursive:true,force:true});
  }
}
run().catch(e=>{console.error(e.message);process.exitCode=1});
