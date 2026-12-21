// Exercise the actual authenticated server pipeline against an Android toolchain.
const {spawn}=require("node:child_process");
const crypto=require("node:crypto");
const fs=require("node:fs");
const path=require("node:path");
const {initial,job}=require("./app.js");
const output=process.argv[2];
if(!output || !process.env.RUI_ANDROID_LINKER)throw Error("Output and Android linker required");
const root=fs.mkdtempSync(path.join(process.cwd(),"mobile/.android-check-"));
const token=crypto.randomBytes(32).toString("hex");
const server=spawn(process.execPath,[path.join(__dirname,"server.js")],{
  env:{...process.env,RUI_BUILD_TOKEN:token,RUI_BUILD_PORT:"0",RUI_BUILD_DIR:root},
  stdio:["ignore","pipe","inherit"]
});
async function main() {
  try {
    const base=await new Promise((resolve,reject)=>{
      server.stdout.on("data",b=>{const m=b.toString().match(/http:\/\/[^\s]+/);if(m)resolve(m[0]);});
      server.on("error",reject);server.on("exit",()=>reject(Error("Server stopped")));
    });
    const headers={"Authorization":"Bearer "+token,"Content-Type":"application/json"};
    const j=job(initial,"android","ci-android");
    const response=await fetch(base+"/api/jobs",{method:"POST",headers,body:JSON.stringify(j)});
    if(!response.ok)throw Error(await response.text());
    let state;
    for(let i=0;i<900;i++) {
      state=await (await fetch(base+"/api/jobs/"+j.id,{headers})).json();
      if(!["queued","running"].includes(state.status))break;
      await new Promise(r=>setTimeout(r,2000));
    }
    if(state.status!=="succeeded") {
      console.error(await (await fetch(base+"/api/jobs/"+j.id+"/log",{headers})).text());
      throw Error("Android build: "+state.status);
    }
    const bytes=Buffer.from(await (await fetch(base+"/api/jobs/"+j.id+"/artifact",{headers})).arrayBuffer());
    if(crypto.createHash("sha256").update(bytes).digest("hex")!==state.sha256)throw Error("Checksum mismatch");
    fs.writeFileSync(output,bytes);
  } finally {server.kill();fs.rmSync(root,{recursive:true,force:true});}
}
main().catch(e=>{console.error(e);process.exitCode=1;});
