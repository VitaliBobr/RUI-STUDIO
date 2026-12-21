// Store-only ZIP, UTF-8 filenames, CRC32 (ZIP specification).
function zipFiles(files) {
  const enc = new TextEncoder(), chunks = [], central = [];
  let offset = 0, centralSize = 0;
  function header(size) { const bytes = new Uint8Array(size); return [bytes,new DataView(bytes.buffer)]; }
  function crc(bytes) {
    let n=0xffffffff;
    for(const b of bytes){n^=b;for(let i=0;i<8;i++)n=(n>>>1)^((n&1)?0xedb88320:0);}
    return (n^0xffffffff)>>>0;
  }
  for(const [name,value] of Object.entries(files)) {
    if(!/^[a-zA-Z0-9_./-]+$/.test(name) || name.includes("..") || name.startsWith("/")) throw Error("Недопустимый путь");
    const path=enc.encode(name), data=enc.encode(value), sum=crc(data);
    const [local,l]=header(30);l.setUint32(0,0x04034b50,true);l.setUint16(4,20,true);l.setUint16(6,0x800,true);
    l.setUint32(14,sum,true);l.setUint32(18,data.length,true);l.setUint32(22,data.length,true);l.setUint16(26,path.length,true);
    const [entry,c]=header(46);c.setUint32(0,0x02014b50,true);c.setUint16(4,20,true);c.setUint16(6,20,true);c.setUint16(8,0x800,true);
    c.setUint32(16,sum,true);c.setUint32(20,data.length,true);c.setUint32(24,data.length,true);c.setUint16(28,path.length,true);c.setUint32(42,offset,true);
    chunks.push(local,path,data);central.push(entry,path);offset+=local.length+path.length+data.length;centralSize+=entry.length+path.length;
  }
  const [end,e]=header(22), count=Object.keys(files).length;
  e.setUint32(0,0x06054b50,true);e.setUint16(8,count,true);e.setUint16(10,count,true);e.setUint32(12,centralSize,true);e.setUint32(16,offset,true);
  return new Blob([...chunks,...central,end],{type:"application/zip"});
}
function projectFiles(doc) {
  const git = 'git="https://github.com/VitaliBobr/RUI-STUDIO",rev="c59f603fd2e0486a2ecf1d7ab7425f339f6d81c7"';
  return {
    "Cargo.toml": '[package]\nname="rui-mobile-app"\nversion="0.1.0"\nedition="2024"\n\n[dependencies]\nrui-model={'+git+'}\nrui-runtime={'+git+'}\nrui-egui={'+git+'}\negui="=0.38.1"\neframe={version="=0.38.1",features=["wgpu"]}\n\n[build-dependencies]\nrui-build={'+git+'}\n\n[workspace]\n',
    "src/greeting/view.rui":doc.rui, "src/greeting/mod.rs":doc.rust,
    "build.rs": 'fn main() -> Result<(), Box<dyn std::error::Error>> {\n    rui_build::compile("greeting")\n}\n',
    "src/main.rs": `mod greeting;
use rui_egui::Mode;
struct App { form: greeting::Form, events: rui_runtime::Pending }
impl eframe::App for App {
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        if !self.events.is_empty() {
            self.form.__rui_commit(std::mem::take(&mut self.events));
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                rui_egui::column(ui, &self.form.plan, &self.form.ui, &self.form.anonymous, &mut self.events, Mode::Live);
            });
        });
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = App { form: greeting::Form::__rui_new(Default::default()), events: Default::default() };
    let title = app.form.plan.title.clone();
    eframe::run_native(&title, Default::default(), Box::new(move |cc| {
        rui_egui::configure(&cc.egui_ctx);
        Ok(Box::new(app))
    }))?;
    Ok(())
}
`
  };
}
function androidProjectFiles(doc) {
  const files=projectFiles(doc);
  const appId=(doc.rui.match(/\bWindow\s+([A-Za-z][A-Za-z0-9_]*)/)?.[1]||"app").toLowerCase();
  files["Cargo.toml"]=files["Cargo.toml"]
    .replace('eframe={version="=0.38.1",features=["wgpu"]}\n','')+
    `\n[lib]
name="rui_android_app"
crate-type=["cdylib"]

[target.'cfg(not(target_os = "android"))'.dependencies]
eframe={version="=0.38.1",features=["wgpu"]}

[target.'cfg(target_os = "android")'.dependencies]
eframe={version="=0.38.1",default-features=false,features=["default_fonts","glow","android-native-activity"]}
winit={version="=0.30.13",default-features=false,features=["android-native-activity"]}
android_logger="=0.15.1"
log="=0.4.35"
`;
  files["src/lib.rs"]=`#[cfg(target_os = "android")]
mod greeting;

#[cfg(target_os = "android")]
struct App { form: greeting::Form, events: rui_runtime::Pending, rendered: bool }

#[cfg(target_os = "android")]
impl eframe::App for App {
    fn logic(&mut self, _: &egui::Context, _: &mut eframe::Frame) {
        if !self.events.is_empty() {
            self.form.__rui_commit(std::mem::take(&mut self.events));
        }
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        egui::Panel::top("android_status_bar").show(ui, |ui| { ui.set_height(32.0); });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                rui_egui::column(ui, &self.form.plan, &self.form.ui, &self.form.anonymous,
                    &mut self.events, rui_egui::Mode::Live);
            });
        });
        if !self.rendered {
            log::info!("RUI_ANDROID_FRAME");
            self.rendered = true;
        }
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_tag("RUI_APP").with_max_level(log::LevelFilter::Info));
    let options = eframe::NativeOptions { android_app: Some(app), ..Default::default() };
    eframe::run_native("RUI", options, Box::new(|cc| {
        rui_egui::configure(&cc.egui_ctx);
        Ok(Box::new(App { form: greeting::Form::__rui_new(Default::default()), events: Default::default(), rendered: false }))
    })).expect("Android renderer");
}
`;
  files["android/settings.gradle"]=`pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }
dependencyResolutionManagement { repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS); repositories { google(); mavenCentral() } }
rootProject.name = "RuiGenerated"
include(":app")
`;
  files["android/build.gradle"]='plugins { id "com.android.application" version "8.7.3" apply false }\n';
  files["android/app/build.gradle"]=`plugins { id "com.android.application" }
android {
    namespace "org.ruistudio.generated"
    compileSdk 35
    defaultConfig {
        applicationId "org.ruistudio.generated.${appId}"
        minSdk 26
        targetSdk 34
        versionCode 1
        versionName "1.0"
    }
}
`;
  files["android/app/src/main/AndroidManifest.xml"]=`<manifest xmlns:android="http://schemas.android.com/apk/res/android">
    <application android:label="RUI" android:hasCode="false" android:allowBackup="false" android:theme="@android:style/Theme.Material.NoActionBar">
        <activity android:name="android.app.NativeActivity" android:exported="true"
            android:configChanges="orientation|keyboardHidden|screenSize">
            <meta-data android:name="android.app.lib_name" android:value="rui_android_app" />
            <intent-filter><action android:name="android.intent.action.MAIN" /><category android:name="android.intent.category.LAUNCHER" /></intent-filter>
        </activity>
    </application>
</manifest>
`;
  return files;
}
"use strict";
const initial = {
  rui: 'Window Greeting "Приветствие" {\n    Column gap=8 padding=16 {\n        TextBox username placeholder="Имя" width=fill\n        Button greet "Поздороваться" -> greet_click\n        Label result\n    }\n}\n',
  rust: 'include!(concat!(env!("OUT_DIR"), "/greeting.rs"));\n\n#[derive(Default)]\npub struct State {}\n\nimpl Form {\n    fn greet_click(&mut self) {\n        self.ui.result.set_text(format!("Привет, {}!", self.ui.username.text()));\n    }\n}\n',
  revision: 0, jobs: []
};
function edit(doc, field, value, base) {
  if (base !== doc.revision) throw Error("Конфликт ревизий");
  if (!["rui","rust"].includes(field) || typeof value !== "string" || value.length > 262144) throw Error("Недопустимый текст");
  if (doc[field] === value) return doc;
  return {...doc, [field]:value, revision:doc.revision+1};
}
function outline(text) {
  const clean = text.replace(/"(?:\\.|[^"\\])*"|\/\/[^\n]*/g, " ");
  const tokens = clean.match(/[A-Za-z_][A-Za-z_0-9]*|[{}]/g) || [];
  const stack = [], result = [];
  let pending = "";
  for (const token of tokens) {
    if (token === "{") { stack.push(pending); pending = ""; }
    else if (token === "}") { stack.pop(); pending = ""; }
    else if (/^(Window|Column|Row|Grid|Canvas|ScrollArea|Label|TextBox|PasswordBox|Button|CheckBox|Slider|ProgressBar|ComboBox|RadioButton|Image)$/.test(token)) {
      result.push("  ".repeat(stack.length) + token); pending = token;
    }
  }
  return result.join("\n");
}
function addWidget(text, kind) {
  if (!["Label","TextBox","PasswordBox","Button","CheckBox","Row","Column"].includes(kind)) throw Error("Неизвестный компонент");
  return insertWidget(text,kind,null);
}
// The tree editor operates on complete lines and leaves the original text intact.
function treeNodes(text) {
  const nodes=[],stack=[];
  let start=0;
  for(const line of text.split("\n")) {
    const clean=line.replace(/"(?:\\.|[^"\\])*"|\/\/.*$/g,"");
    const match=clean.match(/^\s*(Window|Column|Row|Grid|Canvas|ScrollArea|Label|TextBox|PasswordBox|Button|CheckBox|Slider|ProgressBar|ComboBox|RadioButton|Image)\b/);
    if(match) {
      const n={kind:match[1],start,end:start+line.length+1,parent:stack.at(-1)??null,closed:true};
      const index=nodes.push(n)-1;
      if(clean.includes("{")&&!clean.includes("}")){n.closed=false;stack.push(index);}
    } else if(/^\s*}/.test(clean) && stack.length) {
      const n=nodes[stack.pop()];n.end=Math.min(text.length,start+line.length+1);n.closed=true;
    }
    start+=line.length+1;
  }
  return nodes;
}
function insertWidget(text,kind,selected) {
  if(!["Label","TextBox","PasswordBox","Button","CheckBox","Row","Column"].includes(kind))throw Error("Неизвестный компонент");
  const nodes=treeNodes(text);
  const group=selected!==null && ["Column","Row","Grid","Canvas","ScrollArea"].includes(nodes[selected]?.kind) ?
    nodes[selected] : nodes.find(n=>n.kind==="Column");
  if(!group||!group.closed)throw Error("Закройте контейнер");
  const close=text.lastIndexOf("}",group.end-1);
  if(close<group.start || text.slice(close,group.end).trim()!=="}")throw Error("Разместите закрывающую скобку на отдельной строке");
  const lineStart=text.lastIndexOf("\n",close-1)+1;
  if(text.slice(lineStart,close).trim())throw Error("Разместите закрывающую скобку на отдельной строке");
  const indent=(text.slice(lineStart,close).match(/^\s*/)||[""])[0]+"    ";
  let name=kind.toLowerCase(),i=1;
  while(new RegExp("\\b"+name+"\\b").test(text))name=kind.toLowerCase()+"_"+i++;
  const node=kind==="Row"||kind==="Column"?kind+" {\n"+indent+"}":
    kind==="Label"?`Label ${name} "Надпись"`:
    kind==="Button"?`Button ${name} "Кнопка"`:
    kind==="CheckBox"?`CheckBox ${name} "Флажок"`:`${kind} ${name} width=fill`;
  return text.slice(0,lineStart)+indent+node+"\n"+text.slice(lineStart);
}
function removeWidget(text,index) {
  const n=treeNodes(text)[index];
  if(!n||n.kind==="Window"||!n.closed)throw Error("Нельзя удалить этот элемент");
  return text.slice(0,n.start)+text.slice(n.end);
}
function moveWidget(text,index,delta) {
  const nodes=treeNodes(text),n=nodes[index];
  if(!n||n.kind==="Window"||!n.closed)throw Error("Нельзя переместить элемент");
  const siblings=nodes.filter(x=>x.parent===n.parent),other=siblings[siblings.indexOf(n)+delta];
  if(!other||!other.closed)throw Error("Нет соседнего элемента");
  const a=n.start<other.start?n:other,b=a===n?other:n;
  return text.slice(0,a.start)+text.slice(b.start,b.end)+text.slice(a.end,b.start)+text.slice(a.start,a.end)+text.slice(b.end);
}
function job(doc, target, id) {
  if (!["android","linux","windows"].includes(target)) throw Error("Неизвестная цель");
  return {id, revision:doc.revision, target, profile:"release", rui:doc.rui, rust:doc.rust};
}
const words = {
  rui: ["Window","Column","Row","Grid","Canvas","ScrollArea","Label","TextBox","PasswordBox","Button","CheckBox","Slider","ProgressBar","ComboBox","RadioButton","Image","gap","padding","width","height","placeholder"],
  rust: ["impl","struct","pub","fn","let","mut","self","Default","String","Option","Some","None","Result","format","include","env"]
};
function highlight(value, language) {
  const escape = s => s.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;");
  const re = /"(?:\\.|[^"\\])*"|\/\/[^\n]*|\b[A-Za-z_][A-Za-z_0-9]*|\b\d+(?:\.\d+)?/g;
  let out="", last=0;
  for (const m of value.matchAll(re)) {
    out+=escape(value.slice(last,m.index));
    const t=m[0], type=t.startsWith('"')?"string":t.startsWith("//")?"comment":/^\d/.test(t)?"num":words[language].includes(t)?"key":"";
    out+=type?'<span class="tok-'+type+'">'+escape(t)+'</span>':escape(t);
    last=m.index+t.length;
  }
  return out+escape(value.slice(last));
}
function completions(value, cursor, language) {
  const prefix=(value.slice(0,cursor).match(/[A-Za-z_][A-Za-z_0-9]*$/)||[""])[0];
  if (!prefix) return [];
  const identifiers=value.match(/\b[A-Za-z_][A-Za-z_0-9]*\b/g)||[];
  return [...new Set([...words[language],...identifiers])].filter(w=>w.startsWith(prefix)&&w!==prefix).slice(0,8);
}
if(typeof window!=="undefined")window.ruiCompletions=completions;
if (typeof module !== "undefined") module.exports = {initial,edit,outline,addWidget,job,zipFiles,projectFiles,androidProjectFiles,highlight,completions,treeNodes,insertWidget,removeWidget,moveWidget};
if (typeof document !== "undefined") {
  const el = id => document.getElementById(id);
  const key = "rui-mobile-v1";
  let doc = structuredClone(initial), undo = [], redo = [], wasm = null, core = null, selected = null;
  const status = msg => {el("status").textContent=msg;};
  try {const saved=localStorage.getItem(key); if(saved) doc=validate(JSON.parse(saved));} catch(e) {status("Не удалось прочитать черновик: "+e.message);}
  function validate(d) {
    if (!d || typeof d.rui !== "string" || typeof d.rust !== "string" || !Number.isSafeInteger(d.revision) || !Array.isArray(d.jobs)) throw Error("Неверный проект");
    return d;
  }
  function save() {
    try {localStorage.setItem(key,JSON.stringify(doc));status("Ревизия "+doc.revision+" сохранена на устройстве");}
    catch(e){status("Не удалось сохранить: "+e.message);}
    el("tree").textContent=outline(doc.rui);
    const tree=el("nodes");tree.replaceChildren();
    const nodes=treeNodes(doc.rui);
    if(selected!==null&&!nodes[selected])selected=null;
    nodes.forEach((n,i)=>{
      let depth=0,p=n.parent;while(p!==null){depth++;p=nodes[p].parent;}
      const b=document.createElement("button");b.textContent="　".repeat(depth)+n.kind;
      b.setAttribute("aria-pressed",String(i===selected));
      b.onclick=()=>{selected=i;save();};tree.append(b);
    });
    el("list").textContent=doc.jobs.map(j=>j.target+" · ревизия "+j.revision+" · "+(j.status||"ожидает отправки")).join("\n");
    preview();
  }
  function preview() {
    if(core && core.diagnostic())return;
    const nodes=treeNodes(doc.rui);
    if(!nodes.length)return;
    const host=el("preview"),elements=[];
    host.replaceChildren();
    nodes.forEach(n=>{
      const line=doc.rui.slice(n.start,n.end).split("\n")[0];
      const quoted=line.match(/"((?:\\.|[^"\\])*)"/);
      const caption=quoted?quoted[1].replace(/\\"/g,'"'):"";
      let item;
      if(["Window","Column","Row","Grid","Canvas","ScrollArea"].includes(n.kind)) {
        item=document.createElement("div");item.className="preview-group "+(n.kind==="Row"||n.kind==="Grid"?"row":"column");
        const gap=line.match(/gap=(\d+)/),padding=line.match(/padding=(\d+)/);
        if(gap)item.style.gap=Math.min(Number(gap[1]),128)+"px";
        if(padding)item.style.padding=Math.min(Number(padding[1]),128)+"px";
      } else if(n.kind==="Button") {
        item=document.createElement("button");item.textContent=caption||"Кнопка";
      } else if(["TextBox","PasswordBox","CheckBox","Slider"].includes(n.kind)) {
        item=document.createElement("input");
        item.type=({TextBox:"text",PasswordBox:"password",CheckBox:"checkbox",Slider:"range"})[n.kind];
        const placeholder=line.match(/placeholder="([^"]*)"/);
        if(placeholder)item.placeholder=placeholder[1];
      } else {item=document.createElement("span");item.textContent=caption||n.kind;}
      elements.push(item);
      (n.parent===null?host:elements[n.parent]).append(item);
    });
  }
  function resetCore() {
    if(core)core.free();
    core=wasm && doc.revision<=0xffffffff ? new wasm.Document(doc.rui,doc.rust,doc.revision) : null;
  }
  function diagnose() {
    el("diagnostic").textContent=core ? core.diagnostic() : "Проверка RUI доступна после сборки ядра WASM.";
  }
  function render(){
    el("rui").value=doc.rui;el("rust").value=doc.rust;
    for(const field of ["rui","rust"]) {
      el(field).paint();el(field).dispatchEvent(new Event("rui-buffer-reset"));
    }
    resetCore();diagnose();save();
  }
  function change(field,value) {
    try {const next=edit(doc,field,value,doc.revision);if(next===doc)return;
      if(core && core.edit(field,value,doc.revision)!==next.revision)throw Error("Конфликт ревизий");
      undo.push(doc);if(undo.length>100)undo.shift();redo=[];doc=next;diagnose();save();
    }catch(e){status(e.message);}
  }
  // Input events preserve the browser's composition and selection.
  for(const field of ["rui","rust"]) {
    el(field).addEventListener("input",()=>change(field,el(field).value));
    const area=el(field), wrap=document.createElement("div"), preview=document.createElement("pre");
    wrap.className="editor";preview.setAttribute("aria-hidden","true");
    area.before(wrap);wrap.append(preview,area);
    let composing=false;
    function paint() {
      preview.innerHTML=highlight(area.value,field)+"\n";
      preview.scrollTop=area.scrollTop;preview.scrollLeft=area.scrollLeft;
    }
    function suggest() {
      if(composing)return;
      const box=el("suggestions");box.replaceChildren();
      if(document.activeElement!==area)return;
      for(const word of completions(area.value,area.selectionStart,field)) {
        const button=document.createElement("button");button.textContent=word;
        button.onpointerdown=e=>e.preventDefault();
        button.onclick=()=>insert(word);box.append(button);
      }
    }
    function insert(word) {
      const end=area.selectionStart, prefix=(area.value.slice(0,end).match(/[A-Za-z_][A-Za-z_0-9]*$/)||[""])[0];
      area.setRangeText(word,end-prefix.length,area.selectionEnd,"end");
      area.focus();area.dispatchEvent(new Event("input",{bubbles:true}));
    }
    area.addEventListener("input",()=>{paint();suggest();});
    area.addEventListener("scroll",paint);
    area.addEventListener("click",suggest);
    area.addEventListener("compositionstart",()=>{composing=true;el("suggestions").replaceChildren();});
    area.addEventListener("compositionend",()=>{composing=false;paint();suggest();});
    area.addEventListener("keydown",e=>{
      if(e.key==="Tab"&&!e.shiftKey&&!composing) {
        const first=completions(area.value,area.selectionStart,field)[0];
        if(first){e.preventDefault();insert(first);}
      }
    });
    area.paint=paint;
  }
  el("undo").onclick=()=>{if(undo.length){redo.push(doc);const prev=undo.pop();doc={...prev,revision:doc.revision+1,jobs:doc.jobs};render();}};
  el("redo").onclick=()=>{if(redo.length){undo.push(doc);const next=redo.pop();doc={...next,revision:doc.revision+1,jobs:doc.jobs};render();}};
  for(const kind of ["Label","TextBox","PasswordBox","Button","CheckBox","Row","Column"]) {
    const b=document.createElement("button");b.textContent="+ "+kind;
    b.onclick=()=>{try{change("rui",insertWidget(doc.rui,kind,selected));render();}catch(e){status(e.message);}};
    el("palette").append(b);
  }
  el("deleteNode").onclick=()=>{try{
    change("rui",removeWidget(doc.rui,selected));selected=null;render();
  }catch(e){status(e.message);}};
  for(const [id,delta] of [["upNode",-1],["downNode",1]]) {
    el(id).onclick=()=>{try{
      change("rui",moveWidget(doc.rui,selected,delta));selected=null;render();
    }catch(e){status(e.message);}};
  }
  async function deliverBlob(name,blob) {
    if(window.RuiAndroid) {
      if(blob.size>268435456 || !window.RuiAndroid.beginFile(name,blob.type))throw Error("Не удалось начать сохранение");
      try {
        for(let offset=0;offset<blob.size;offset+=196608) {
          const data=await new Promise((resolve,reject)=>{
            const reader=new FileReader();reader.onload=()=>resolve(reader.result.split(",")[1]);
            reader.onerror=reject;reader.readAsDataURL(blob.slice(offset,offset+196608));
          });
          if(!window.RuiAndroid.appendFile(data))throw Error("Ошибка записи файла");
        }
        window.RuiAndroid.finishFile();return;
      } catch(e) {window.RuiAndroid.abortFile();throw e;}
    }
    const url=URL.createObjectURL(blob);
    const a=document.createElement("a");a.href=url;a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
  }
  function download(name,data) {
    deliverBlob(name,new Blob([JSON.stringify(data,null,2)],{type:"application/json"})).catch(e=>status(e.message));
  }
  el("export").onclick=async()=>{
    try {
      await deliverBlob("rui-project.zip",zipFiles(projectFiles(doc)));
    } catch(e){status(e.message);}
  };
  el("exportAndroid").onclick=async()=>{
    try {await deliverBlob("rui-android-project.zip",zipFiles(androidProjectFiles(doc)));}
    catch(e){status(e.message);}
  };
  el("backup").onclick=()=>download("rui-draft.json",doc);
  el("open").onclick=()=>el("import").click();
  el("import").onchange=async()=>{
    try {const file=el("import").files[0];if(!file)return;
      const incoming=validate(JSON.parse(await file.text()));
      if(!confirm("Заменить текущий черновик?"))return;
      undo.push(doc);redo=[];doc={...incoming,revision:Math.max(doc.revision,incoming.revision)+1};render();
    }catch(e){status(e.message);}finally{el("import").value="";}
  };
  el("queue").onclick=()=>{doc={...doc,jobs:[...doc.jobs,job(doc,el("target").value,crypto.randomUUID())]};save();};
  el("jobs").onclick=()=>download("rui-build-queue.json",doc.jobs);
  const offsets=new Map(), logs=new Map();
  if(window.RuiAndroid)el("serverAddressLabel").hidden=false;
  async function api(url, options={}) {
    const token=el("token").value;
    if(!token)throw Error("Введите токен сервера");
    let base="";
    if(window.RuiAndroid) {
      const endpoint=new URL(el("serverAddress").value);
      if(endpoint.protocol!=="https:"||endpoint.username||endpoint.password||endpoint.pathname!=="/"||endpoint.search||endpoint.hash)
        throw Error("Укажите HTTPS-адрес сервера без пути");
      base=endpoint.origin;
    }
    const response=await fetch(base+url,{...options,redirect:"error",headers:{"Content-Type":"application/json","Authorization":"Bearer "+token}});
    if(!response.ok)throw Error((await response.json()).error||"Ошибка сервера");
    return response;
  }
  function updateJob(id,statusValue) {
    doc={...doc,jobs:doc.jobs.map(j=>j.id===id?{...j,status:statusValue}:j)};save();
  }
  async function refresh() {
    const artifacts=el("artifacts");artifacts.replaceChildren();
    for(const j of doc.jobs.filter(j=>j.status)) {
      const state=await (await api("/api/jobs/"+j.id)).json();
      updateJob(j.id,state.status);
      const chunk=await (await api("/api/jobs/"+j.id+"/log?offset="+(offsets.get(j.id)||0))).json();
      offsets.set(j.id,chunk.offset);logs.set(j.id,(logs.get(j.id)||"")+chunk.text);
      if(state.status==="succeeded") {
        const b=document.createElement("button");b.textContent="Скачать "+j.target+" r"+j.revision;
        b.onclick=async()=>{try {
          const blob=await (await api("/api/jobs/"+j.id+"/artifact")).blob();
          await deliverBlob(j.target==="android"?"rui-app.apk":j.target==="windows"?"rui-app.exe":"rui-app",blob);
        }catch(e){status(e.message);}};
        artifacts.append(b);
      }
    }
    el("buildlog").textContent=[...logs].map(([id,log])=>id+"\n"+log).join("\n");
  }
  el("send").onclick=async()=>{try {
    for(const j of doc.jobs.filter(j=>!j.status)) {
      const state=await (await api("/api/jobs",{method:"POST",body:JSON.stringify(j)})).json();
      updateJob(j.id,state.status);
    }
    await refresh();
  }catch(e){status(e.message);}};
  el("refresh").onclick=async()=>{try{await refresh();}catch(e){status(e.message);}};
  const analysisId=crypto.randomUUID();
  el("analyze").onclick=async()=>{try {
    const area=el("rust"),source=area.value,offset=area.selectionStart;
    status("Анализ Rust…");
    const data=await (await api("/api/completion",{method:"POST",body:JSON.stringify({
      id:analysisId,rui:doc.rui,rust:source,offset
    })})).json();
    if(area.value!==source){status("Код изменился. Повторите анализ.");return;}
    const box=el("semantic");box.replaceChildren();
    function position(p) {
      const lines=source.split("\n");
      if(p.line<0||p.line>=lines.length||p.character<0||p.character>lines[p.line].length)throw Error("Неверная позиция");
      return lines.slice(0,p.line).reduce((n,s)=>n+s.length+1,0)+p.character;
    }
    for(const item of data.items) {
      const b=document.createElement("button");b.textContent=item.label;b.title=item.detail;
      b.onclick=()=>{try {
        if(area.value!==source)throw Error("Код изменился. Повторите анализ.");
        const prefix=(source.slice(0,offset).match(/[A-Za-z_][A-Za-z_0-9]*$/)||[""])[0];
        const start=item.range?position(item.range.start):offset-prefix.length;
        const end=item.range?position(item.range.end):offset;
        area.setRangeText(item.insert,start,end,"end");area.focus();area.dispatchEvent(new Event("input",{bubbles:true}));box.replaceChildren();
      }catch(e){status(e.message);}};
      box.append(b);
    }
    status("Подсказок Rust: "+data.items.length);
  }catch(e){status(e.message);}};
  render();
  if(!window.RuiAndroid && "serviceWorker" in navigator)navigator.serviceWorker.register("./sw.js").catch(()=>{});
  // The text editor remains usable before the optional WASM bundle is installed.
  import("./wasm/rui_mobile_core.js").then(async module=>{
    await module.default();wasm=module;resetCore();diagnose();
  }).catch(()=>{});
}
