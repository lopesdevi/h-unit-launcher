// Exercise the real Rust HTTP client and Worker, substituting only the provider response and edge bindings.
import {createServer} from "node:http";
import {spawn} from "node:child_process";
import {createHash,randomBytes} from "node:crypto";
import {once} from "node:events";
import assert from "node:assert/strict";
import worker,{analysis_schema,hardware_schema} from "../proxy/src/index.js";
const token=randomBytes(32).toString("hex");
const hash=createHash("sha256").update(token).digest("hex");
let validated=0;
const provider={preset:"Balanced",alternative:"Performance",confidence:"medium",budget_percent:"75",component:"presentmon",
 tier:"intermediario",target_resolution:"1920x1080",upscaler:"none",upscaler_mode:"native",texture_quality:"medium",ray_tracing:"off",frame_generation:"off",bottleneck:"balanced",frame_rate_target:"60",reason_codes:["display_matches_gpu"],recommended_tweaks:["game_mode"]};
assert(!analysis_schema.safeParse({...provider,command:"forbidden"}).success);
globalThis.caches={default:{match:async()=>null,put:async()=>{}}};
globalThis.fetch=async(url,init)=>{
 assert(String(url?.url||url).startsWith("https://api.anthropic.com/"));
 const data=JSON.parse(init.body);
 assert.equal(data.model,"claude-haiku-5-5");
 assert.equal(JSON.parse(data.messages[0].content).cpu.name,"");
 assert.equal(data.output_config.format.type,"json_schema");
 validated++;
 return Response.json({id:"local",type:"message",role:"assistant",model:data.model,content:[{type:"text",text:JSON.stringify(provider)}],stop_reason:"end_turn",usage:{input_tokens:1,output_tokens:1}});
};
const env={ANTHROPIC_API_KEY:"local-test-only",CLIENT_HASHES:hash,RATE_LIMITER:{limit:()=>({success:true})},BUDGET:{get:()=>({fetch:async()=>new Response(null,{status:204})}),idFromName:x=>x}};
const server=createServer(async(req,res)=>{
 try{
 const chunks=[];for await(const b of req)chunks.push(b);
 const body=Buffer.concat(chunks);
 const payload=hardware_schema.parse(JSON.parse(body));
 assert(!hardware_schema.safeParse({...payload,query:"test"}).success);
 const result=await worker.fetch(new Request("http://localhost"+req.url,{method:"POST",body,headers:req.headers}),env,{waitUntil(){}});
 res.writeHead(result.status,{"content-type":"application/json"});res.end(await result.text());
 }catch(e){console.error(e.message);res.writeHead(500);res.end();}
});
server.listen(0,"127.0.0.1");await once(server,"listening");
try{
 const proc=spawn("cargo",["test","--manifest-path","src-tauri/Cargo.toml","--locked","worker_contract","--","--ignored"],{
 stdio:"inherit",env:{...process.env,HUNIT_PROXY_URL:"http://127.0.0.1:"+server.address().port,HUNIT_CLIENT_TOKEN:token}});
 assert.equal((await once(proc,"exit"))[0],0);
 assert.equal(validated,1);
}finally{server.close();}
