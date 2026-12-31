// Optional developer check. Counts only synthetic examples, never real chats.
const {spawnSync}=require('node:child_process');
const {getEncoding}=require("js-tiktoken");
const encoding=getEncoding("o200k_base");
const binary=process.argv[2];
const requests=[
 {jsonrpc:"2.0",method:"initialize",params:{protocolVersion:"2025-11-25"},id:1},
 {jsonrpc:"2.0",method:"notifications/initialized"},
 {jsonrpc:"2.0",method:"tools/list",id:2}
];
const reply=spawnSync(binary,['--mcp'],{input:requests.map(v=>JSON.stringify(v)).join('\n')+'\n',encoding:'utf8'});
if(reply.status!==0) throw new Error(reply.stderr);
const rows=reply.stdout.trim().split('\n').map(JSON.parse);
const tools=rows[1].result.tools;
if(rows.length!==2 || tools.length!==1 || tools[0].name!=="progress") throw new Error("unexpected MCP contract");
const n=a=>encoding.encode(JSON.stringify(a)).length;
const values=[["A",76,"run"],["B",42,"stuck"],["C",89,"run"],["D",31,"wait"],["E",57,"slow"],["F",18,"run"]];
console.log(JSON.stringify({encoding:"o200k_base",definition:n(tools[0]),arguments:n({}),samples:[1,3,6].map(count=>({tasks:count,tokens:n(values.slice(0,count))}))}));
