const test = require("node:test");
const assert = require("node:assert/strict");
const {initial,edit,outline,addWidget,job,zipFiles,projectFiles,androidProjectFiles,highlight,completions,treeNodes,insertWidget,removeWidget,moveWidget} = require("./app.js");
test("revision conflicts preserve document",()=>{
  const next=edit(initial,"rui","changed",0);
  assert.equal(next.revision,1);
  assert.throws(()=>edit(next,"rust","bad",0));
  assert.equal(initial.revision,0);
});
test("Android export includes native activity and a stable application id",()=>{
  const files=androidProjectFiles(initial);
  assert.match(files["Cargo.toml"],/android-native-activity/);
  assert.match(files["src/lib.rs"],/fn android_main/);
  assert.match(files["android/app/build.gradle"],/org\.ruistudio\.generated\.greeting/);
  assert.match(files["android/app/src/main/AndroidManifest.xml"],/android\.app\.NativeActivity/);
});
test("highlight escapes HTML and identifies tokens",()=>{
  const html=highlight('Window "<script>" // note\n 12',"rui");
  assert.match(html,/tok-key/);assert.match(html,/tok-comment/);
  assert.match(html,/&lt;script&gt;/);assert.doesNotMatch(html,/<script>/);
});
test("completion uses language vocabulary and document names",()=>{
  assert.equal(completions("But",3,"rui")[0],"Button");
  assert.ok(completions("customer_name\ncustomer_",23,"rust").includes("customer_name"));
});
test("widget insertion keeps the document structure",()=>{
  const next=addWidget(initial.rui,"Row");
  assert.match(next,/Row \{/);assert.match(outline(next),/Row/);
});
test("groups are editable and deletable with their children",()=>{
  const withRow=insertWidget(initial.rui,"Row",1);
  const row=treeNodes(withRow).findIndex(n=>n.kind==="Row");
  const nested=insertWidget(withRow,"Button",row);
  const nodes=treeNodes(nested), index=nodes.findIndex(n=>n.kind==="Row");
  assert.equal(nodes[index+1].parent,index);
  assert.equal(removeWidget(nested,index),initial.rui);
  const moved=moveWidget(nested,index,-1);
  assert.notEqual(moved,nested);
  assert.equal(treeNodes(moved).filter(n=>n.kind==="Row").length,1);
});
test("outline ignores strings and comments",()=>{
  assert.equal(outline('Window X { Column { Label "Button" // Row\n Button } }'),"Window\n  Column\n    Label\n    Button");
});
test("queue captures immutable revision",()=>{
  const j=job(initial,"android","abc");
  assert.equal(j.revision,0);assert.equal(j.rui,initial.rui);
  assert.throws(()=>job(initial,"invalid","abc"));
});
test("zip has correct signatures and rejects traversal",async()=>{
  const blob=zipFiles(projectFiles(initial));
  const bytes=new Uint8Array(await blob.arrayBuffer());
  assert.deepEqual([...bytes.slice(0,4)],[80,75,3,4]);
  assert.throws(()=>zipFiles({"../secret":"x"}));
  assert.ok(projectFiles(initial)["src/greeting/mod.rs"]);
});
