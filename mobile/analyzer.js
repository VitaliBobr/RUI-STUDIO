// Minimal LSP client for a trusted local rust-analyzer process.
const {spawn}=require("node:child_process");
const {pathToFileURL}=require("node:url");
const fs=require("node:fs");
const path=require("node:path");
const {projectFiles}=require("./app.js");

class Analyzer {
  constructor(dir,doc,executable) {
    this.dir=dir;this.pending=new Map();this.next=1;this.version=0;this.last=Date.now();
    for(const [name,value] of Object.entries(projectFiles(doc))) {
      const file=path.join(dir,name);fs.mkdirSync(path.dirname(file),{recursive:true});fs.writeFileSync(file,value);
    }
    this.uri=pathToFileURL(path.join(dir,"src/greeting/mod.rs")).href;
    this.child=spawn(executable,[],{cwd:dir,stdio:["pipe","pipe","pipe"],shell:false});
    this.buffer=Buffer.alloc(0);
    this.child.stdout.on("data",b=>this.receive(b));
    this.child.stderr.resume();
    this.child.on("error",e=>this.fail(e));
    this.child.on("exit",()=>this.fail(Error("rust-analyzer завершился")));
    this.child.stdin.on("error",e=>this.fail(e));
    this.ready=this.init();
    this.ready.catch(()=>{});
    this.chain=Promise.resolve();
  }
  send(message) {
    const body=Buffer.from(JSON.stringify({jsonrpc:"2.0",...message}));
    this.child.stdin.write(Buffer.concat([Buffer.from("Content-Length: "+body.length+"\r\n\r\n"),body]));
  }
  notify(method,params){this.send({method,params});}
  request(method,params) {
    const id=this.next++;
    return new Promise((resolve,reject)=>{
      const timer=setTimeout(()=>{this.pending.delete(id);reject(Error("Тайм-аут rust-analyzer"));},90000);
      this.pending.set(id,{resolve,reject,timer});this.send({id,method,params});
    });
  }
  receive(chunk) {
    this.buffer=Buffer.concat([this.buffer,chunk]);
    while(true) {
      const split=this.buffer.indexOf("\r\n\r\n");if(split<0)return;
      const header=this.buffer.subarray(0,split).toString();
      const size=Number(/Content-Length:\s*(\d+)/i.exec(header)?.[1]);
      if(!Number.isSafeInteger(size)||size>16000000){this.fail(Error("Неверный ответ LSP"));this.child.kill();return;}
      if(this.buffer.length<split+4+size)return;
      let msg;
      try {msg=JSON.parse(this.buffer.subarray(split+4,split+4+size).toString());}
      catch {this.fail(Error("Неверный JSON LSP"));this.child.kill();return;}
      this.buffer=this.buffer.subarray(split+4+size);
      if(msg.method && msg.id!==undefined) {
        const result=msg.method==="workspace/configuration"?(msg.params?.items||[]).map(()=>null):null;
        this.send({id:msg.id,result});
      } else if(msg.id!==undefined) {
        const p=this.pending.get(msg.id);if(!p)continue;
        clearTimeout(p.timer);this.pending.delete(msg.id);
        if(msg.error)p.reject(Error(msg.error.message));else p.resolve(msg.result);
      }
    }
  }
  fail(error) {
    for(const p of this.pending.values()){clearTimeout(p.timer);p.reject(error);}
    this.pending.clear();
  }
  async init() {
    await this.request("initialize",{processId:process.pid,rootUri:pathToFileURL(this.dir).href,
      initializationOptions:{cargo:{buildScripts:{enable:true}},procMacro:{enable:true}},
      capabilities:{workspace:{configuration:true},textDocument:{completion:{completionItem:{snippetSupport:false}}}}});
    this.notify("initialized",{});
    this.notify("textDocument/didOpen",{textDocument:{uri:this.uri,languageId:"rust",version:0,text:fs.readFileSync(path.join(this.dir,"src/greeting/mod.rs"),"utf8")}});
  }
  complete(doc,offset) {
    this.last=Date.now();
    const run=async()=>{
      await this.ready;
      fs.writeFileSync(path.join(this.dir,"src/greeting/view.rui"),doc.rui);
      this.notify("textDocument/didChange",{textDocument:{uri:this.uri,version:++this.version},contentChanges:[{text:doc.rust}]});
      const prefix=doc.rust.slice(0,offset),lines=prefix.split("\n");
      const position={line:lines.length-1,character:lines.at(-1).length};
      const result=await this.request("textDocument/completion",{textDocument:{uri:this.uri},position});
      return (Array.isArray(result)?result:result?.items||[]).slice(0,30).map(i=>({
        label:i.label,detail:i.detail||"",insert:i.textEdit?.newText||i.insertText||i.label,
        range:i.textEdit?.range||i.textEdit?.replace||null
      }));
    };
    const result=this.chain.then(run);this.chain=result.catch(()=>{});return result;
  }
  close(){this.fail(Error("Сессия закрыта"));this.child.kill();}
}
module.exports={Analyzer};
