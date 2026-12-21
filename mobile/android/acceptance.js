// Read-only device inventory for a human acceptance report.
const {execFileSync}=require("node:child_process");
function collect(run) {
  const prop=name=>run(["shell","getprop",name]).trim();
  const memory=run(["shell","cat","/proc/meminfo"]).match(/^MemTotal:\s+(\d+)\s+kB/m);
  const disk=run(["shell","df","-k","/data"]).trim().split("\n").at(-1).trim().split(/\s+/);
  const pkg=run(["shell","dumpsys","package","org.ruistudio.mobile"]);
  return {
    protocol:"RUI-037/1",capturedAt:new Date().toISOString(),
    device:{model:prop("ro.product.model"),sdk:prop("ro.build.version.sdk"),
      abi:prop("ro.product.cpu.abi"),emulatorFlag:prop("ro.kernel.qemu"),
      screen:run(["shell","wm","size"]).trim(),density:run(["shell","wm","density"]).trim(),
      memoryKiB:memory?Number(memory[1]):null,dataAvailableKiB:disk.length>=4?Number(disk[3]):null},
    editor:{version:pkg.match(/versionName=([^\s]+)/)?.[1]||null},
    checks:[
      "offline-create-rui-cyrillic","offline-save-restart-restore","touch-keyboard-and-composition",
      "tablet-layout","browser-offline-reload","reconnect-three-targets",
      "revision-preserved-after-disconnect","revoked-device-denied"
    ].map(id=>({id,status:"pending",notes:""})),
    localAndroidBuild:{protocol:"RUI-036",status:"not-tested",notes:""}
  };
}
module.exports={collect};
if(require.main===module) {
  const args=process.argv.slice(2);
  if(args.length && !(args.length===2&&args[0]==="--serial")) {
    console.error("Usage: node mobile/android/acceptance.js [--serial SERIAL]");process.exit(2);
  }
  try {
    const prefix=args.length?["-s",args[1]]:[];
    const run=cmd=>execFileSync(process.env.ADB||"adb",[...prefix,...cmd],{encoding:"utf8",timeout:15000});
    console.log(JSON.stringify(collect(run),null,2));
  } catch(e) {console.error("ADB inventory failed: "+e.message);process.exitCode=1;}
}
