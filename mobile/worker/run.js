#!/usr/bin/env node
// Trusted host-side launcher. Only the project directory is mounted.
const {spawn}=require("node:child_process");
const crypto=require("node:crypto");
const fs=require("node:fs");
const runtime=process.env.RUI_CONTAINER_RUNTIME||"docker";
const image=process.env.RUI_WORKER_IMAGE||"rui-studio-worker:dev5";
if(process.argv[2]!=="linux" || process.platform!=="linux" || !process.getuid) {
  console.error("This worker supports Linux hosts and the linux target only");process.exit(1);
}
const project=fs.realpathSync(process.cwd());
if(project.includes(",")){console.error("Project path contains a comma");process.exit(1);}
const name="rui-"+crypto.randomBytes(12).toString("hex");
const args=["run","--rm","--pull=never","--name",name,"--network=none","--read-only",
  "--cap-drop=ALL","--security-opt=no-new-privileges","--pids-limit=256","--memory=4g","--cpus=2",
  "--tmpfs","/tmp:rw,exec,nosuid,size=3g","--user",process.getuid()+":"+process.getgid(),
  "--mount","type=bind,source="+project+",target=/project",image];
const child=spawn(runtime,args,{stdio:"inherit",shell:false});
let stopping=false;
function stop() {
  if(stopping)return;stopping=true;
  const cleanup=spawn(runtime,["rm","-f",name],{stdio:"ignore",shell:false});
  cleanup.on("error",()=>{});child.kill();
}
const timer=setTimeout(()=>{stop();process.exitCode=1;},20*60*1000);
process.on("SIGTERM",stop);process.on("SIGINT",stop);
child.on("error",e=>console.error(e.message));
child.on("close",code=>{clearTimeout(timer);process.exitCode=stopping?1:(code??1);});
