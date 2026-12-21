const test=require("node:test");
const assert=require("node:assert/strict");
const fs=require("node:fs");
const path=require("node:path");
const {spawn}=require("node:child_process");
const {once}=require("node:events");
const {initial,job}=require("./app.js");

test("paired devices are scoped, revocable and never pass admin secrets to workers",async()=>{
  const dir=fs.mkdtempSync(path.join(__dirname,".devices-test-"));
  const runner=path.join(dir,"runner");
  fs.writeFileSync(runner,`#!/usr/bin/env node
const fs=require("node:fs"),path=require("node:path");
if(process.env.RUI_BUILD_TOKEN)process.exit(2);
const out=path.join(process.cwd(),"target/x86_64-unknown-linux-gnu/release");
fs.mkdirSync(out,{recursive:true});fs.writeFileSync(path.join(out,"rui-mobile-app"),"isolated");
`,{mode:0o755});
  const admin="administrator-token-0123456789012345";
  const child=spawn(process.execPath,[path.join(__dirname,"server.js")],{
    env:{...process.env,RUI_BUILD_TOKEN:admin,RUI_BUILD_DIR:path.join(dir,"builds"),RUI_BUILD_PORT:"0",RUI_ISOLATED_RUNNER:runner},
    stdio:["ignore","pipe","inherit"]
  });
  try {
    const base=await new Promise((resolve,reject)=>{
      child.stdout.on("data",b=>{const m=b.toString().match(/http:\/\/[^\s]+/);if(m)resolve(m[0]);});
      child.on("error",reject);child.on("exit",()=>reject(Error("Server stopped")));
    });
    const api=(token,url,method="GET",body)=>fetch(base+url,{method,headers:{Authorization:"Bearer "+token,"Content-Type":"application/json"},body:body===undefined?undefined:JSON.stringify(body)});
    async function issue(project,label) {
      const r=await api(admin,"/api/devices","POST",{project,label});assert.equal(r.status,201);return r.json();
    }
    const a=await issue("alpha","Phone"),a2=await issue("alpha","Tablet"),b=await issue("beta","Other");
    assert.equal((await api(a.token,"/api/devices")).status,403);
    const snapshot=job(initial,"linux","shared-id");
    assert.equal((await api(a.token,"/api/jobs","POST",snapshot)).status,202);
    assert.equal((await api(b.token,"/api/jobs/shared-id")).status,404);
    assert.equal((await api(admin,"/api/jobs/shared-id")).status,404);
    assert.equal((await api(b.token,"/api/jobs","POST",snapshot)).status,202);
    let state;
    for(let i=0;i<100;i++) {
      state=await (await api(a2.token,"/api/jobs/shared-id")).json();
      if(!["queued","running"].includes(state.status))break;
      await new Promise(r=>setTimeout(r,50));
    }
    assert.equal(state.status,"succeeded");
    assert.equal(await (await api(a2.token,"/api/jobs/shared-id/artifact")).text(),"isolated");
    assert.equal((await api(admin,"/api/devices/"+a.device.id,"DELETE")).status,200);
    assert.equal((await api(a.token,"/api/jobs/shared-id")).status,401);
    assert.equal((await api(a2.token,"/api/jobs/shared-id")).status,200);
    const registry=fs.readFileSync(path.join(dir,"builds/.devices.json"),"utf8");
    assert.ok(!registry.includes(a.token));
  } finally {
    const exited=once(child,"exit");child.kill();await exited;
    fs.rmSync(dir,{recursive:true,force:true});
  }
});
