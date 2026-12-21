// Trusted, single-user local build service. Cargo executes project build scripts.
const http = require("node:http");
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");
const {spawn} = require("node:child_process");
const {projectFiles,androidProjectFiles} = require("./app.js");
const {Analyzer} = require("./analyzer.js");
const token = process.env.RUI_BUILD_TOKEN;
if (!token || token.length < 24) throw Error("Set RUI_BUILD_TOKEN to a random secret of at least 24 characters");
const root = path.resolve(process.env.RUI_BUILD_DIR || "./rui-builds");
fs.mkdirSync(root,{recursive:true});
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
function save(j) {
  const tmp=path.join(root,j.id,"state.tmp");
  fs.writeFileSync(tmp,JSON.stringify(j));fs.renameSync(tmp,path.join(root,j.id,"state.json"));
}
for(const id of fs.readdirSync(root)) {
  if(!safeId(id))continue;
  try {
    const j=JSON.parse(fs.readFileSync(path.join(root,id,"state.json"),"utf8"));
    if(j.id!==id || !Object.hasOwn(targets,j.target))continue;
    if(j.status==="running") {j.status="interrupted";save(j);}
    jobs.set(id,j);if(j.status==="queued")queue.push(j);
  } catch {}
}
function runNext() {
  if(busy || !queue.length)return;
  busy=true;
  const j=queue.shift(), dir=path.join(root,j.id), src=path.join(dir,"project");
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
        const artifact=path.join(dir,j.target==="android"?"app.apk":j.target==="windows"?"app.exe":"app");
        fs.copyFileSync(binary,artifact);
        j.sha256=crypto.createHash("sha256").update(fs.readFileSync(artifact)).digest("hex");
      }
    } catch {j.status="failed";}
    save(j);busy=false;runNext();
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
function authorized(req) {
  const supplied=Buffer.from(req.headers.authorization||"");
  const expected=Buffer.from("Bearer "+token);
  return supplied.length===expected.length && crypto.timingSafeEqual(supplied,expected);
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
    if(!authorized(req))return json(res,401,{error:"Unauthorized"});
    if(req.method==="POST" && url.pathname==="/api/completion") {
      if(!process.env.RUI_ANALYZER)return json(res,503,{error:"Задайте RUI_ANALYZER на сервере"});
      let size=0;const chunks=[];
      for await(const chunk of req) {
        size+=chunk.length;if(size>1100000)return json(res,413,{error:"Too large"});chunks.push(chunk);
      }
      const d=JSON.parse(Buffer.concat(chunks).toString());
      if(!safeId(d.id)||typeof d.rui!=="string"||typeof d.rust!=="string"||
        d.rui.length>262144||d.rust.length>262144||!Number.isSafeInteger(d.offset)||
        d.offset<0||d.offset>d.rust.length)return json(res,400,{error:"Invalid document"});
      let a=analyzers.get(d.id);
      if(!a) {
        if(analyzers.size>=2)return json(res,429,{error:"Лимит сессий анализа"});
        const dir=path.join(analysisRoot,d.id);
        fs.rmSync(dir,{recursive:true,force:true});fs.mkdirSync(dir,{recursive:true});
        a=new Analyzer(dir,d,process.env.RUI_ANALYZER);analyzers.set(d.id,a);
      }
      try {return json(res,200,{items:await a.complete(d,d.offset)});}
      catch(e) {a.close();analyzers.delete(d.id);throw e;}
    }
    if(req.method==="POST" && url.pathname==="/api/jobs") {
      let size=0;const chunks=[];
      for await(const chunk of req) {
        size+=chunk.length;if(size>1100000)return json(res,413,{error:"Too large"});chunks.push(chunk);
      }
      const j=JSON.parse(Buffer.concat(chunks).toString());
      if(j.target==="android"&&!process.env.RUI_ANDROID_LINKER)
        return json(res,503,{error:"Настройте RUI_ANDROID_LINKER для сборки APK"});
      if(!safeId(j.id)||!Object.hasOwn(targets,j.target)||j.profile!=="release"||
        !Number.isSafeInteger(j.revision)||j.revision<0||
        typeof j.rui!=="string"||typeof j.rust!=="string"||j.rui.length>262144||j.rust.length>262144)
        return json(res,400,{error:"Invalid job or unsupported target"});
      const fingerprint=crypto.createHash("sha256").update(JSON.stringify([j.revision,j.target,j.profile,j.rui,j.rust])).digest("hex");
      if(jobs.has(j.id)) {
        const old=jobs.get(j.id);
        return old.fingerprint===fingerprint?json(res,200,old):json(res,409,{error:"ID conflict"});
      }
      if(queue.length>=8)return json(res,429,{error:"Queue full"});
      const dir=path.join(root,j.id),src=path.join(dir,"project");
      fs.mkdirSync(dir);
      for(const [name,value] of Object.entries(j.target==="android"?androidProjectFiles(j):projectFiles(j))) {
        const file=path.join(src,name);fs.mkdirSync(path.dirname(file),{recursive:true});fs.writeFileSync(file,value);
      }
      const state={id:j.id,revision:j.revision,target:j.target,status:"queued",fingerprint};
      save(state);jobs.set(j.id,state);queue.push(state);json(res,202,state);runNext();return;
    }
    const match=url.pathname.match(/^\/api\/jobs\/([a-zA-Z0-9-]+)(?:\/(log|artifact))?$/);
    if(req.method==="GET"&&match&&jobs.has(match[1])) {
      const j=jobs.get(match[1]),dir=path.join(root,j.id);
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
