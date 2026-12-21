// Materialize the same project that the browser exports for CI verification.
const fs=require("node:fs");
const path=require("node:path");
const {initial,projectFiles,androidProjectFiles}=require("./app.js");
if(!process.argv[2])throw Error("Destination directory required");
for(const [name,value] of Object.entries(process.argv[3]==="android"?androidProjectFiles(initial):projectFiles(initial))) {
  const file=path.join(process.argv[2],name);
  fs.mkdirSync(path.dirname(file),{recursive:true});fs.writeFileSync(file,value);
}
