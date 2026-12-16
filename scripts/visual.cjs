// Isolated renderer tests. IPC responses come from visual_snapshot, never from a user's library.
const {chromium}=require("playwright");
const {readFileSync,writeFileSync}=require("node:fs");
const {join,resolve}=require("node:path");
const {pathToFileURL}=require("node:url");
const assert=require("node:assert/strict");
const dir=process.env.HUNIT_VISUAL_DIR;
const data=JSON.parse(readFileSync(join(dir,"snapshot.json")));
async function main(){
  const browser=await chromium.launch();
  const issues=[], results=[];
  try{
    for(const populated of [false,true]) for(const [width,height,scale] of [[1240,800,1],[1040,680,1.25],[1280,720,1.5],[960,540,2]]){
      const page=await browser.newPage({viewport:{width,height},deviceScaleFactor:scale,reducedMotion:"reduce",offline:true});
      page.setDefaultTimeout(5000);
      page.on("pageerror",e=>issues.push(e.message));
      await page.addInitScript(({payload,populated})=>{
        if(populated)payload.overview.games=[payload.game];
        payload.console_snapshot={session:null,lines:[],total:0,findings:[],crash_report:null,live:false};
        payload.console_history=[];
        payload.check_update={configured:false};
        window.__TAURI__={core:{invoke:async key=>{
          if(!(key in payload))throw Error("Unexpected IPC "+key);
          return structuredClone(payload[key]);
        }},event:{listen:async(name,cb)=>{if(name==="performance_sample")for(const sample of payload.samples)cb({payload:sample})}},window:{getCurrentWindow:()=>({})}};
      },{payload:data,populated});
      await page.goto(pathToFileURL(resolve("src/index.html")).href);
      await page.waitForSelector("#view h1").catch(async e=>{throw Error(e.message+await page.locator("#view").innerText())});
      const views=await page.locator(".rail-item").evaluateAll(nodes=>nodes.map(n=>n.dataset.view));
      assert(views.length>=10);
      for(const id of [...views,...(populated?["saves-tab","general","compatibility","profiles","sessions"]:[])]){
        if(id==="saves-tab"){
          await page.locator('[data-view="saves"]').click();
          await page.getByText("Gerenciar saves",{exact:true}).click();
          await page.getByText("Sessão de teste",{exact:false}).first().waitFor();
        }else if(!views.includes(id)){
          await page.locator('[role="tab"]').nth(["profiles","general","compatibility","saves-tab","sessions"].indexOf(id)).click();
          if(id==="compatibility")await page.getByText("Resultado",{exact:true}).waitFor();
        }else {
          const target=page.locator('[data-view="'+id+'"]').first();
          if(!(await target.isVisible())) await page.locator('.rail-more summary').click();
          await target.click();
        }
        await page.locator("#view progress[aria-label]").first().waitFor({state:"hidden"});
        const label=await page.locator("#crumb").textContent();
        const key=(populated?"game-":"")+id;
        await page.evaluate(()=>Promise.all([...document.images].map(i=>i.decode())));
        const errors=await page.evaluate(()=>{
          const failures=[];
          for(const el of document.querySelectorAll("body,.view,.rail,.statusbar,button,.card,.card-body,.head,.stat,.row-actions,.check,.window,.shell")){
            if(el.scrollWidth>el.clientWidth+2)failures.push([el.className,el.scrollWidth-el.clientWidth]);
          }
          if(/undefined|NaN|\[object Object\]/.test(document.body.innerText))failures.push("invalid text");
          return failures;
        });
        if(errors.length)issues.push([scale,key,errors]);
        results.push({width,height,scale,key,label});
        await page.screenshot({path:join(dir,key+"-"+scale+".png"),animations:"disabled",scale:"css"});
      }
      const about=page.locator('[data-view="about"]');
      if(!(await about.isVisible())) await page.locator('.rail-more summary').click();
      await about.click();
      await page.locator('#view select:has(option[value="saves"])').selectOption("saves");
      await page.locator('#view label').filter({hasText:"Reduzir movimento"}).locator("input").click();
      await page.reload();
      await page.waitForSelector('[data-view="saves"][aria-current="page"]');
      assert(await page.locator("html").evaluate(n=>n.classList.contains("reduce-motion")));
      await page.close();
    }
    writeFileSync(join(dir,"results.json"),JSON.stringify({results,issues},null,2));
    console.log(results.length,"views",JSON.stringify(issues).slice(0,1600));
    assert.equal(issues.length,0);
  }finally{await browser.close()}
}
main().catch(e=>{console.error(e);process.exitCode=1});
