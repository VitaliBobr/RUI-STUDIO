// Integration test for the real offline OCI worker.
const {spawn}=require("node:child_process");
const {once}=require("node:events");
const crypto=require("node:crypto");
const fs=require("node:fs");
const path=require("node:path");
const {initial,job}=require("../app.js");
const target=process.argv[2]||"linux";
const dir=fs.mkdtempSync(path.join(process.env.RUNNER_TEMP||__dirname,"rui-worker-"));
const admin=crypto.randomBytes(32).toString("hex");
const child=spawn(process.execPath,[path.join(__dirname,"../server.js")],{
  env:{...process.env,RUI_BUILD_TOKEN:admin,RUI_BUILD_DIR:dir,RUI_BUILD_PORT:"0",
    RUI_ISOLATED_RUNNER:path.join(__dirname,"run.js"),RUI_ISOLATED_TARGETS:target},
  stdio:["ignore","pipe","inherit"]
});
async function main() {
  try {
    const base=await new Promise((resolve,reject)=>{
      child.stdout.on("data",b=>{const m=b.toString().match(/http:\/\/[^\s]+/);if(m)resolve(m[0]);});
      child.on("error",reject);child.on("exit",()=>reject(Error("Server stopped")));
    });
    const api=(token,url,method="GET",body)=>fetch(base+url,{method,headers:{
      Authorization:"Bearer "+token,"Content-Type":"application/json"
    },body:body===undefined?undefined:JSON.stringify(body)});
    const issued=await api(admin,"/api/devices","POST",{project:"ci",label:"worker"});
    if(!issued.ok)throw Error(await issued.text());
    const {token,device}=await issued.json(),j=job(initial,target,"smoke");
    const submitted=await api(token,"/api/jobs","POST",j);
    if(!submitted.ok)throw Error(await submitted.text());
    let state;
    for(let i=0;i<600;i++) {
      state=await (await api(token,"/api/jobs/smoke")).json();
      if(!["queued","running"].includes(state.status))break;
      await new Promise(r=>setTimeout(r,2000));
    }
    if(state.status!=="succeeded") {
      console.error(await (await api(token,"/api/jobs/smoke/log")).text());
      throw Error("Worker: "+state.status);
    }
    const bytes=Buffer.from(await (await api(token,"/api/jobs/smoke/artifact")).arrayBuffer());
    const magic={linux:"7f454c46",windows:"4d5a",android:"504b0304"}[target];
    if(bytes.subarray(0,magic.length/2).toString("hex")!==magic ||
      crypto.createHash("sha256").update(bytes).digest("hex")!==state.sha256)throw Error("Invalid artifact");
    await api(admin,"/api/devices/"+device.id,"DELETE");
    if((await api(token,"/api/jobs/smoke")).status!==401)throw Error("Revocation failed");
    console.log("Isolated offline "+target+" build verified");
  } finally {
    if(child.exitCode===null){const exited=once(child,"exit");child.kill();await exited;}
    fs.rmSync(dir,{recursive:true,force:true});
  }
}
main().catch(e=>{console.error(e);process.exitCode=1;});
