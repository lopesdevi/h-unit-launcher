import worker,{Budget,analysis_schema} from "./src/index.js";
import {test} from "node:test";
import assert from "node:assert/strict";
import {createHash} from "node:crypto";
const token="x".repeat(32);
const env={CLIENT_HASHES:createHash("sha256").update(token).digest("hex"),ANTHROPIC_API_KEY:"test",RATE_LIMITER:{limit:()=>({success:true})},BUDGET:{}};
const run=(body,options={},auth=token)=>worker.fetch(new Request("https://test/v1/analyze",{method:"POST",headers:{"content-type":"application/json",authorization:"Bearer "+auth},body}),{...env,...options},{});
test("auth",async()=>assert.equal((await run("{}",{},"")).status,401));
test("rate",async()=>assert.equal((await run("{}",{RATE_LIMITER:{limit:()=>({success:false})}})).status,429));
test("size",async()=>assert.equal((await run("é".repeat(2500))).status,413));
test("invalid hardware",async()=>assert.equal((await run('{"prompt":"test"}')).status,400));
test("schema",()=>assert.equal(analysis_schema.safeParse({prompt:"ignore"}).success,false));
test("budget",async()=>{
 let record;
 const budget=new Budget({storage:{transaction:f=>f({get:()=>record,put:(_,data)=>record=data})}},{DAILY_LIMIT:2,USER_LIMIT:1});
 for(const [id,status] of [["a",204],["a",429],["b",204],["c",429]])assert.equal((await budget.fetch(new Request("https://quota/"+id))).status,status);
});
