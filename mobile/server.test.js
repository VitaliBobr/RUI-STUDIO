const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const path=require("node:path");
const {spawn}=require("node:child_process");
const {initial,job}=require("./app.js");

test("authenticated queue is idempotent and serves build artifacts",async()=>{
  const dir=fs.mkdtempSync(path.join(__dirname,".server-test-"));
  const cargo=path.join(dir,"cargo"),token="test-token-012345678901234567890";
  fs.writeFileSync(cargo,`#!/usr/bin/env node
const fs=require("node:fs"),path=require("node:path");
const target=process.argv[process.argv.indexOf("--target")+1];
const out=path.join("target",target,"release");
fs.mkdirSync(out,{recursive:true});fs.writeFileSync(path.join(out,"rui-mobile-app"),"artifact");
console.log("build complete");
`,{mode:0o755});
  const child=spawn(process.execPath,[path.join(__dirname,"server.js")],{
    env:{...process.env,PATH:dir+path.delimiter+process.env.PATH,RUI_BUILD_TOKEN:token,RUI_BUILD_DIR:path.join(dir,"builds"),RUI_BUILD_PORT:"0"},
    stdio:["ignore","pipe","pipe"]
  });
  try {
    const port=await new Promise((resolve,reject)=>{
      child.stdout.on("data",b=>{const m=b.toString().match(/127\.0\.0\.1:(\d+)/);if(m)resolve(m[1]);});
      child.on("error",reject);child.on("exit",()=>reject(Error("Server exited")));
    });
    const base="http://127.0.0.1:"+port;
    const headers={"Authorization":"Bearer "+token,"Content-Type":"application/json"};
    const send=j=>fetch(base+"/api/jobs",{method:"POST",headers,body:JSON.stringify(j)});
    assert.equal((await fetch(base+"/api/jobs/nope")).status,401);
    const j=job(initial,"linux","test-job");
    assert.equal((await send(j)).status,202);
    assert.equal((await send(j)).status,200);
    assert.equal((await send({...j,rust:"changed"})).status,409);
    let state;
    for(let i=0;i<100;i++){
      state=await (await fetch(base+"/api/jobs/test-job",{headers})).json();
      if(state.status!=="queued"&&state.status!=="running")break;
      await new Promise(r=>setTimeout(r,50));
    }
    assert.equal(state.status,"succeeded");assert.ok(state.sha256);
    assert.equal(await (await fetch(base+"/api/jobs/test-job/artifact",{headers})).text(),"artifact");
    const log=await (await fetch(base+"/api/jobs/test-job/log?offset=0",{headers})).json();
    assert.match(log.text,/build complete/);
  } finally {child.kill();fs.rmSync(dir,{recursive:true,force:true});}
});
