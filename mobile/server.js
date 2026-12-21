// Trusted, single-user local build service. Cargo executes project build scripts.
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");
const {spawn} = require("node:child_process");
const {projectFiles,androidProjectFiles} = require("./app.js");
const {Analyzer} = require("./analyzer.js");
const {Devices} = require("./devices.js");
const token = process.env.RUI_BUILD_TOKEN;
if (!token || token.length < 24) throw Error("Set RUI_BUILD_TOKEN to a random secret of at least 24 characters");
const root = path.resolve(process.env.RUI_BUILD_DIR || "./rui-builds");
fs.mkdirSync(root,{recursive:true});
const devices=new Devices(root);
const projectsRoot=path.join(root,".projects");
fs.mkdirSync(projectsRoot,{recursive:true});
const targets = {linux:"x86_64-unknown-linux-gnu",windows:"x86_64-pc-windows-gnu",android:"aarch64-linux-android"};
const androidAbis={"arm64-v8a":"aarch64-linux-android","x86_64":"x86_64-linux-android"};
const androidAbi=process.env.RUI_ANDROID_ABI||"arm64-v8a";
if(!Object.hasOwn(androidAbis,androidAbi))throw Error("Unsupported RUI_ANDROID_ABI");
const jobs = new Map(), queue = [];
const analyzers=new Map();
const analysisRoot=path.join(root,".analysis");
if(process.env.RUI_ANALYZER)fs.mkdirSync(analysisRoot,{recursive:true});
const cleanup=setInterval(()=>{
  for(const [id,a] of analyzers)if(Date.now()-a.last>300000) {
    a.close();analyzers.delete(id);fs.rmSync(path.join(analysisRoot,id),{recursive:true,force:true});
  }
},60000);
cleanup.unref();
process.on("exit",()=>{for(const a of analyzers.values())a.close();});
let busy=false;
const safeId = id => typeof id==="string" && /^[a-zA-Z0-9-]{1,80}$/.test(id);
const jobKey=(scope,id)=>scope+"/"+id;
const jobDir=(scope,id)=>scope?path.join(projectsRoot,scope,id):path.join(root,id);
function save(j) {
  const dir=jobDir(j.scope||"",j.id),tmp=path.join(dir,"state.tmp");
  fs.writeFileSync(tmp,JSON.stringify(j));fs.renameSync(tmp,path.join(dir,"state.json"));
}
function loadJobs(scope,dir) {
 for(const id of fs.readdirSync(dir)) {
  if(!safeId(id))continue;
  try {
    const j=JSON.parse(fs.readFileSync(path.join(dir,id,"state.json"),"utf8"));
    if(j.id!==id || !Object.hasOwn(targets,j.target))continue;
    j.scope=scope;
    if(j.status==="running") {j.status="interrupted";save(j);}
    jobs.set(jobKey(scope,id),j);if(j.status==="queued")queue.push(j);
  } catch {}
 }
}
loadJobs("",root);
const {validProject}=require("./devices.js");
for(const scope of fs.readdirSync(projectsRoot))if(validProject(scope)&&fs.statSync(path.join(projectsRoot,scope)).isDirectory())
  loadJobs(scope,path.join(projectsRoot,scope));
function runNext() {
  if(busy || !queue.length)return;
  busy=true;
  const j=queue.shift(), dir=jobDir(j.scope||"",j.id), src=path.join(dir,"project");
  j.status="running";save(j);
  const log=fs.createWriteStream(path.join(dir,"build.log"));
  const target=j.target==="android"?androidAbis[androidAbi]:targets[j.target];
  let written=0;
  const append=b=>{if(written<1048576){const part=b.subarray(0,1048576-written);log.write(part);written+=part.length;}};
  function run(command,args,env,done) {
    const child=spawn(command,args,{cwd:src,env,stdio:["ignore","pipe","pipe"],shell:false});
    child.stdout.on("data",append);child.stderr.on("data",append);
    child.on("error",e=>append(Buffer.from(e.message)));
    child.on("close",done);
  }
  function finish(code) {
    log.end();
    const binary=j.target==="android" ? path.join(src,"android/app/build/outputs/apk/debug/app-debug.apk") :
      path.join(src,"target",target,"release",j.target==="windows"?"rui-mobile-app.exe":"rui-mobile-app");
    j.status=code===0&&fs.existsSync(binary)?"succeeded":"failed";
    try {
      if(j.status==="succeeded") {
        if(j.scope && !fs.realpathSync(binary).startsWith(fs.realpathSync(src)+path.sep))
          throw Error("Artifact outside project");
        const artifact=path.join(dir,j.target==="android"?"app.apk":j.target==="windows"?"app.exe":"app");
        fs.copyFileSync(binary,artifact);
        j.sha256=crypto.createHash("sha256").update(fs.readFileSync(artifact)).digest("hex");
      }
    } catch {j.status="failed";}
    save(j);busy=false;runNext();
  }
  if(j.scope) {
    const runner=process.env.RUI_ISOLATED_RUNNER;
    if(!runner) {append(Buffer.from("Isolated runner is not configured"));finish(1);return;}
    // Never pass the administrator token or server environment to a project worker.
    const env={};
    for(const key of ["PATH","HOME","SystemRoot","DOCKER_HOST","DOCKER_CONTEXT","RUI_WORKER_IMAGE","RUI_CONTAINER_RUNTIME","ANDROID_HOME"])
      if(process.env[key])env[key]=process.env[key];
    run(runner,[j.target],env,finish);return;
  }
  if(j.target==="android") {
    const linker=process.env.RUI_ANDROID_LINKER;
    if(!linker) {append(Buffer.from("RUI_ANDROID_LINKER is not configured"));finish(1);return;}
    const key=target.replace(/-/g,"_");
    const env={...process.env,["CARGO_TARGET_"+key.toUpperCase()+"_LINKER"]:linker,["CC_"+key]:linker,
      ["CARGO_TARGET_"+key.toUpperCase()+"_RUSTFLAGS"]:"-C link-arg=-Wl,-z,max-page-size=16384"};
    run("cargo",["build","--release","--target",target,"--lib"],env,code=>{
      if(code!==0){finish(code);return;}
      try {
        const dest=path.join(src,"android/app/src/main/jniLibs",androidAbi);
        fs.mkdirSync(dest,{recursive:true});
        fs.copyFileSync(path.join(src,"target",target,"release/librui_android_app.so"),path.join(dest,"librui_android_app.so"));
      } catch(e) {append(Buffer.from(e.message));finish(1);return;}
      run(process.env.RUI_GRADLE||"gradle",["-p","android",":app:assembleDebug"],process.env,finish);
    });
  } else {
    run("cargo",["build","--release","--target",target],process.env,finish);
  }
}
function identify(req) {
  const authorization=req.headers.authorization||"";
  const supplied=Buffer.from(authorization);
  const expected=Buffer.from("Bearer "+token);
  if(supplied.length===expected.length && crypto.timingSafeEqual(supplied,expected))return {admin:true,scope:""};
  return authorization.startsWith("Bearer ")?devices.identify(authorization.slice(7)):null;
}
function json(res,code,data) {
  res.writeHead(code,{"Content-Type":"application/json","Cache-Control":"no-store"});res.end(JSON.stringify(data));
}
const files={"/":"index.html","/index.html":"index.html","/app.js":"app.js","/sw.js":"sw.js","/manifest.webmanifest":"manifest.webmanifest","/icon.svg":"icon.svg","/wasm/rui_mobile_core.js":"wasm/rui_mobile_core.js","/wasm/rui_mobile_core_bg.wasm":"wasm/rui_mobile_core_bg.wasm"};
files["/icon-192.png"]="icon-192.png";files["/icon-512.png"]="icon-512.png";
files["/editor.bundle.js"]="editor.bundle.js";
const mime={".html":"text/html; charset=utf-8",".js":"text/javascript; charset=utf-8",".webmanifest":"application/manifest+json",".wasm":"application/wasm",".svg":"image/svg+xml",".png":"image/png"};
const server=http.createServer(async(req,res)=>{
  try {
    const url=new URL(req.url,"http://localhost");
    const origin=req.headers.origin;
    if(process.env.RUI_ANDROID_ACCESS==="1" && origin==="https://appassets.androidplatform.net") {
      res.setHeader("Access-Control-Allow-Origin",origin);
      res.setHeader("Vary","Origin");
      res.setHeader("Access-Control-Allow-Methods","GET, POST, OPTIONS");
      res.setHeader("Access-Control-Allow-Headers","Authorization, Content-Type");
      if(req.method==="OPTIONS" && url.pathname.startsWith("/api/")) {res.writeHead(204);res.end();return;}
    }
    if(req.method==="GET" && Object.hasOwn(files,url.pathname)) {
      const file=path.join(__dirname,files[url.pathname]);
      if(!fs.existsSync(file))return json(res,404,{error:"WASM bundle not installed"});
      res.writeHead(200,{"Content-Type":mime[path.extname(file)],"X-Content-Type-Options":"nosniff"});
      fs.createReadStream(file).pipe(res);return;
    }
    if(!url.pathname.startsWith("/api/"))return json(res,404,{error:"Not found"});
    const identity=identify(req);
    if(!identity)return json(res,401,{error:"Unauthorized"});
    const scope=identity.scope;
    if(url.pathname==="/api/devices" || url.pathname.startsWith("/api/devices/")) {
      if(!identity.admin)return json(res,403,{error:"Administrator required"});
      if(req.method==="GET"&&url.pathname==="/api/devices")return json(res,200,devices.list());
      if(req.method==="POST"&&url.pathname==="/api/devices") {
        let body="",size=0;
        for await(const chunk of req) {
          size+=chunk.length;if(size>4096)return json(res,413,{error:"Too large"});body+=chunk.toString();
        }
        const d=JSON.parse(body);
        return json(res,201,devices.issue(d.project,d.label));
      }
      const m=url.pathname.match(/^\/api\/devices\/([a-f0-9-]+)$/);
      if(req.method==="DELETE"&&m)return devices.revoke(m[1])?json(res,200,{revoked:true}):json(res,404,{error:"Not found"});
      return json(res,404,{error:"Not found"});
    }
    if(req.method==="POST" && url.pathname==="/api/completion") {
      if(scope)return json(res,503,{error:"Семантический анализ доступен только администратору сервера"});
      if(!process.env.RUI_ANALYZER)return json(res,503,{error:"Задайте RUI_ANALYZER на сервере"});
      let size=0;const chunks=[];
      for await(const chunk of req) {
        size+=chunk.length;if(size>1100000)return json(res,413,{error:"Too large"});chunks.push(chunk);
      }
      const d=JSON.parse(Buffer.concat(chunks).toString());
      if(!safeId(d.id)||typeof d.rui!=="string"||typeof d.rust!=="string"||
        d.rui.length>262144||d.rust.length>262144||!Number.isSafeInteger(d.offset)||
        d.offset<0||d.offset>d.rust.length)return json(res,400,{error:"Invalid document"});
      const analysisId=crypto.createHash("sha256").update(scope+":"+d.id).digest("hex");
      let a=analyzers.get(analysisId);
      if(!a) {
        if(analyzers.size>=2)return json(res,429,{error:"Лимит сессий анализа"});
        const dir=path.join(analysisRoot,analysisId);
        fs.rmSync(dir,{recursive:true,force:true});fs.mkdirSync(dir,{recursive:true});
        a=new Analyzer(dir,d,process.env.RUI_ANALYZER);analyzers.set(analysisId,a);
      }
      try {return json(res,200,{items:await a.complete(d,d.offset)});}
      catch(e) {a.close();analyzers.delete(analysisId);throw e;}
    }
    if(req.method==="POST" && url.pathname==="/api/jobs") {
      let size=0;const chunks=[];
      for await(const chunk of req) {
        size+=chunk.length;if(size>1100000)return json(res,413,{error:"Too large"});chunks.push(chunk);
      }
      const j=JSON.parse(Buffer.concat(chunks).toString());
      const isolatedTargets=(process.env.RUI_ISOLATED_TARGETS||"linux").split(",").map(s=>s.trim());
      if(scope&&(!process.env.RUI_ISOLATED_RUNNER||!isolatedTargets.includes(j.target)))
        return json(res,503,{error:"Для этой цели не настроен изолированный сборщик"});
      if(!scope&&j.target==="android"&&!process.env.RUI_ANDROID_LINKER)
        return json(res,503,{error:"Настройте RUI_ANDROID_LINKER для сборки APK"});
      if(!safeId(j.id)||!Object.hasOwn(targets,j.target)||j.profile!=="release"||
        !Number.isSafeInteger(j.revision)||j.revision<0||
        typeof j.rui!=="string"||typeof j.rust!=="string"||j.rui.length>262144||j.rust.length>262144)
        return json(res,400,{error:"Invalid job or unsupported target"});
      const fingerprint=crypto.createHash("sha256").update(JSON.stringify([j.revision,j.target,j.profile,j.rui,j.rust])).digest("hex");
      const key=jobKey(scope,j.id);
      if(jobs.has(key)) {
        const old=jobs.get(key);
        return old.fingerprint===fingerprint?json(res,200,old):json(res,409,{error:"ID conflict"});
      }
      if(queue.length>=8)return json(res,429,{error:"Queue full"});
      const dir=jobDir(scope,j.id),src=path.join(dir,"project");
      fs.mkdirSync(path.dirname(dir),{recursive:true});fs.mkdirSync(dir);
      for(const [name,value] of Object.entries(j.target==="android"?androidProjectFiles(j):projectFiles(j))) {
        const file=path.join(src,name);fs.mkdirSync(path.dirname(file),{recursive:true});fs.writeFileSync(file,value);
      }
      const state={id:j.id,scope,revision:j.revision,target:j.target,status:"queued",fingerprint};
      save(state);jobs.set(key,state);queue.push(state);json(res,202,state);runNext();return;
    }
    const match=url.pathname.match(/^\/api\/jobs\/([a-zA-Z0-9-]+)(?:\/(log|artifact))?$/);
    if(req.method==="GET"&&match&&jobs.has(jobKey(scope,match[1]))) {
      const j=jobs.get(jobKey(scope,match[1])),dir=jobDir(scope,j.id);
      if(!match[2])return json(res,200,j);
      if(match[2]==="log") {
        const file=path.join(dir,"build.log");
        const data=fs.existsSync(file)?fs.readFileSync(file):Buffer.alloc(0);
        const offset=Number(url.searchParams.get("offset")||0);
        if(!Number.isSafeInteger(offset)||offset<0||offset>data.length)return json(res,400,{error:"Invalid offset"});
        return json(res,200,{text:data.subarray(offset).toString("utf8"),offset:data.length});
      }
      if(j.status!=="succeeded")return json(res,409,{error:"Artifact unavailable"});
      const file=path.join(dir,j.target==="android"?"app.apk":j.target==="windows"?"app.exe":"app");
      res.writeHead(200,{"Content-Type":"application/octet-stream","Cache-Control":"no-store"});
      fs.createReadStream(file).pipe(res);return;
    }
    json(res,404,{error:"Not found"});
  } catch(e) {if(!res.headersSent)json(res,400,{error:e.message});else res.destroy();}
});
server.listen(Number(process.env.RUI_BUILD_PORT||8765),"127.0.0.1",()=>{
  console.log("RUI Mobile: http://127.0.0.1:"+server.address().port);
  runNext();
});
