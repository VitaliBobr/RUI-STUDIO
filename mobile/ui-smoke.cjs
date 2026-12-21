// Browser smoke test. Install playwright-core and provide CHROME_PATH.
const {chromium}=require("playwright-core");
const {spawn}=require("node:child_process");
const fs=require("node:fs");
const path=require("node:path");
const assert=require("node:assert/strict");
const dir=fs.mkdtempSync(path.join(__dirname,".ui-test-"));
const server=spawn(process.execPath,[path.join(__dirname,"server.js")],{
  env:{...process.env,RUI_BUILD_TOKEN:"ui-test-token-012345678901234567890",RUI_BUILD_PORT:"0",RUI_BUILD_DIR:dir},
  stdio:["ignore","pipe","inherit"]
});
async function main() {
  let browser;
  try {
    const url=await new Promise((resolve,reject)=>{
      server.stdout.on("data",b=>{const m=b.toString().match(/http:\/\/[^\s]+/);if(m)resolve(m[0]);});
      server.on("error",reject);server.on("exit",()=>reject(Error("Server stopped")));
    });
    browser=await chromium.launch({executablePath:process.env.CHROME_PATH||"google-chrome",headless:true,args:["--no-sandbox"]});
    const context=await browser.newContext({viewport:{width:390,height:844}});
    const page=await context.newPage();
    const errors=[];page.on("pageerror",e=>errors.push(e.message));
    await page.goto(url);
    await page.waitForFunction(()=>document.querySelector("#diagnostic").textContent==="");
    const editors=page.locator(".cm-content");
    assert.equal(await editors.count(),2);
    await editors.nth(1).click();
    await editors.nth(1).press("Control+End");
    const oldRust=await page.locator("#rust").inputValue();
    await page.keyboard.type("// smoke");
    assert.notEqual(await page.locator("#rust").inputValue(),oldRust);
    await page.locator("#undo").click();
    await page.locator("#nodes button").nth(1).click();
    await page.getByRole("button",{name:"+ Row",exact:true}).click();
    assert.match(await page.locator("#rui").inputValue(),/Row \{/);
    await page.locator("#nodes button").filter({hasText:"Row"}).click();
    await page.locator("#deleteNode").click();
    assert.doesNotMatch(await page.locator("#rui").inputValue(),/Row \{/);
    await page.locator("#target").selectOption("linux");await page.locator("#queue").click();
    await page.evaluate(async()=>{await navigator.serviceWorker.ready;});
    await context.setOffline(true);await page.reload();
    assert.match(await page.locator("#list").innerText(),/linux/);
    assert.deepEqual(errors,[]);
  } finally {
    if(browser)await browser.close();
    server.kill();fs.rmSync(dir,{recursive:true,force:true});
  }
}
main().catch(e=>{console.error(e);process.exitCode=1;});
