// Optional, offline developer check. Counts only synthetic progress rows.
const {getEncoding}=require("js-tiktoken");
const encoding=getEncoding("o200k_base");
const n=a=>encoding.encode(JSON.stringify(a)).length;
const values=[["A",76,"run"],["B",42,"stuck"],["C",89,"run"],["D",31,"wait"],["E",57,"slow"],["F",18,"run"]];
console.log(JSON.stringify({encoding:"o200k_base",arguments:n({}),samples:[1,3,6].map(count=>({tasks:count,tokens:n(values.slice(0,count))}))}));
