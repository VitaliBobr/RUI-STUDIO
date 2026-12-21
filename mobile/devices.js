// Local administrator CLI and persistent device credentials.
const fs=require("node:fs");
const path=require("node:path");
const crypto=require("node:crypto");
const hash=s=>crypto.createHash("sha256").update(s).digest("hex");
const validProject=s=>typeof s==="string" && /^[a-z][a-z0-9-]{0,63}$/.test(s);
class Devices {
  constructor(root) {
    this.file=path.join(root,".devices.json");
    this.records=fs.existsSync(this.file)?JSON.parse(fs.readFileSync(this.file,"utf8")):[];
    if(!Array.isArray(this.records)||this.records.some(r=>!r||!validProject(r.project)||
      typeof r.id!=="string"||typeof r.hash!=="string"||!/^[a-f0-9]{64}$/.test(r.hash)))
      throw Error("Invalid device registry");
  }
  save() {
    const tmp=this.file+".tmp";
    fs.writeFileSync(tmp,JSON.stringify(this.records),{mode:0o600});
    fs.chmodSync(tmp,0o600);fs.renameSync(tmp,this.file);
  }
  list() {return this.records.map(({hash:_,...record})=>record);}
  issue(project,label) {
    if(!validProject(project)||typeof label!=="string"||!label.trim()||label.length>80)
      throw Error("Invalid project or device label");
    const secret="rui_"+crypto.randomBytes(32).toString("hex");
    const record={id:crypto.randomUUID(),project,label:label.trim(),created:new Date().toISOString(),revoked:null,hash:hash(secret)};
    this.records.push(record);
    try {this.save();} catch(e){this.records.pop();throw e;}
    const {hash:_,...device}=record;
    return {device,token:secret};
  }
  revoke(id) {
    const r=this.records.find(x=>x.id===id);
    if(!r)return false;
    if(!r.revoked) {
      r.revoked=new Date().toISOString();
      try {this.save();} catch(e){r.revoked=null;throw e;}
    }
    return true;
  }
  identify(secret) {
    if(!secret.startsWith("rui_")||secret.length!==68)return null;
    const digest=hash(secret),r=this.records.find(x=>!x.revoked&&x.hash===digest);
    return r?{admin:false,scope:r.project}:null;
  }
}
module.exports={Devices,validProject};
if(require.main===module) {
  (async()=>{
    const [command,...args]=process.argv.slice(2);
    const token=process.env.RUI_BUILD_TOKEN;
    if(!token)throw Error("Set RUI_BUILD_TOKEN to the server administrator token");
    const base="http://127.0.0.1:"+(process.env.RUI_BUILD_PORT||8765);
    let url="/api/devices",method="GET",body;
    if(command==="issue"&&args.length===2) {method="POST";body=JSON.stringify({project:args[0],label:args[1]});}
    else if(command==="revoke"&&args.length===1) {method="DELETE";url+="/"+encodeURIComponent(args[0]);}
    else if(command!=="list"||args.length)throw Error("Usage: node mobile/devices.js list | issue PROJECT LABEL | revoke ID");
    const res=await fetch(base+url,{method,body,headers:{Authorization:"Bearer "+token,"Content-Type":"application/json"}});
    const data=await res.json();if(!res.ok)throw Error(data.error||res.status);
    console.log(JSON.stringify(data,null,2));
  })().catch(e=>{console.error(e.message);process.exitCode=1;});
}
