#!/usr/bin/env node
// Trusted host-side launcher. SDK components are mounted read-only.
const {spawn}=require("node:child_process");
const crypto=require("node:crypto");
const fs=require("node:fs");
const runtime=process.env.RUI_CONTAINER_RUNTIME||"docker";
const target=process.argv[2];
const image=target==="linux"?(process.env.RUI_WORKER_IMAGE||"rui-studio-worker:dev5"):"rui-studio-worker:dev5-"+target;
if(!["linux","windows","android"].includes(target) || process.platform!=="linux" || !process.getuid) {
  console.error("This worker supports Linux hosts with linux, windows or android targets");process.exit(1);
}
const project=fs.realpathSync(process.cwd());
if(project.includes(",")){console.error("Project path contains a comma");process.exit(1);}
const name="rui-"+crypto.randomBytes(12).toString("hex");
const args=["run","--rm","--pull=never","--name",name,"--network=none","--read-only",
  "--cap-drop=ALL","--security-opt=no-new-privileges","--pids-limit=256","--memory=4g","--cpus=2",
  "--tmpfs","/tmp:rw,exec,nosuid,size=3g","--user",process.getuid()+":"+process.getgid(),
  "--mount","type=bind,source="+project+",target=/project"];
if(target==="android") {
  const sdk=process.env.ANDROID_HOME;
  if(!sdk)throw Error("Set ANDROID_HOME");
  for(const [name,folder] of Object.entries({tools:"build-tools/35.0.0",platform:"platforms/android-35",ndk:"ndk/27.2.12479018"})) {
    const source=fs.realpathSync(sdk+"/"+folder);
    if(source.includes(","))throw Error("Invalid SDK path");
    args.push("--mount","type=bind,source="+source+",target=/sdk/"+name+",readonly");
  }
}
args.push(image,target);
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
