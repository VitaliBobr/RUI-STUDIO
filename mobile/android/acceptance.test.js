const test=require("node:test");
const assert=require("node:assert/strict");
const {collect}=require("./acceptance.js");
test("inventory leaves acceptance checks pending and uses read-only adb commands",()=>{
  const calls=[];
  const report=collect(args=>{
    calls.push(args);
    if(args[1]==="getprop")return "test";
    if(args[1]==="cat")return "MemTotal:  123456 kB\n";
    if(args[1]==="df")return "Filesystem 1K-blocks Used Available Use% Mounted\n/dev/data 1000 200 800 20% /data";
    if(args[1]==="dumpsys")return "versionName=5.0.0-dev";
    return "test";
  });
  assert.equal(report.device.memoryKiB,123456);
  assert.equal(report.device.dataAvailableKiB,800);
  assert.equal(report.editor.version,"5.0.0-dev");
  assert.ok(report.checks.every(c=>c.status==="pending"));
  assert.equal(report.localAndroidBuild.status,"not-tested");
  assert.ok(calls.every(c=>c[0]==="shell"&&["getprop","cat","df","dumpsys","wm"].includes(c[1])));
});
