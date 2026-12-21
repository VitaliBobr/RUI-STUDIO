const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const path=require("node:path");
const {Analyzer}=require("./analyzer.js");
const {initial}=require("./app.js");

test("LSP framing, initialization and completion",async()=>{
  const dir=fs.mkdtempSync(path.join(__dirname,".lsp-test-"));
  const executable=path.join(dir,"fake-analyzer");
  fs.writeFileSync(executable,`#!/usr/bin/env node
let buf=Buffer.alloc(0);
process.stdin.on("data",chunk=>{
  buf=Buffer.concat([buf,chunk]);
  while(true){
    const n=buf.indexOf("\\r\\n\\r\\n");if(n<0)return;
    const size=Number(/Content-Length:\\s*(\\d+)/i.exec(buf.subarray(0,n).toString())[1]);
    if(buf.length<n+4+size)return;
    const msg=JSON.parse(buf.subarray(n+4,n+4+size).toString());buf=buf.subarray(n+4+size);
    if(msg.id!==undefined){
      const body=Buffer.from(JSON.stringify({jsonrpc:"2.0",id:msg.id,result:msg.method==="initialize"?{}:[{label:"text",insertText:"text()"}]}));
      process.stdout.write("Content-Length: "+body.length+"\\r\\n\\r\\n");process.stdout.write(body);
    }
  }
});
`,{mode:0o755});
  const a=new Analyzer(path.join(dir,"project"),initial,executable);
  try {
    const items=await a.complete(initial,0);
    assert.equal(items[0].insert,"text()");
    assert.equal(a.version,1);
  } finally {a.close();fs.rmSync(dir,{recursive:true,force:true});}
});
