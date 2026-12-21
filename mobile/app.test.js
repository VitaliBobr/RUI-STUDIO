const test = require("node:test");
const assert = require("node:assert/strict");
const {initial,edit,outline,addWidget,job,zipFiles,projectFiles,highlight,completions} = require("./app.js");
test("revision conflicts preserve document",()=>{
  const next=edit(initial,"rui","changed",0);
  assert.equal(next.revision,1);
  assert.throws(()=>edit(next,"rust","bad",0));
  assert.equal(initial.revision,0);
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
  assert.match(next,/Row \{\}/);assert.match(outline(next),/Row/);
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
