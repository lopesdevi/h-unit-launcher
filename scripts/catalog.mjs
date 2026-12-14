import {readFileSync,writeFileSync,mkdirSync} from "node:fs";
import {sign,verify,createPrivateKey,createPublicKey} from "node:crypto";
import assert from "node:assert/strict";
const bytes=readFileSync("catalog/presets.json");
const {entries,version,packages=[]}=JSON.parse(bytes);
assert(bytes.length<47000 && Number.isInteger(version) && version>0 && entries.length>0 && entries.length<=64);
assert.equal(new Set(entries.map(p=>p.name)).size,entries.length);
for(const {name,art,settings:{fps,sync,latency}} of entries){
  assert(name && ["engine","station","summit","city","archive","memory","gpu"].includes(art));
  assert(Number.isInteger(fps)&&fps>=24&&fps<=360&&[-1,0,1].includes(sync)&&[0,1,2,3].includes(latency));
}
assert.equal(new Set(packages.map(p=>p.id)).size,packages.length);
for(const p of packages){
 assert(/^[a-z0-9.-]{1,64}$/.test(p.id)&&/^[a-f0-9]{64}$/.test(p.sha256));
 assert(Number.isSafeInteger(p.bytes)&&p.bytes>0&&p.bytes<=134217728);
 if(p.kind==="presentmon"){
  assert(/^\d+\.\d+\.\d+$/.test(p.version));
  assert.equal(p.url,"https://github.com/GameTechDev/PresentMon/releases/download/v"+p.version+"/PresentMon-"+p.version+"-x64.exe");
  assert.equal(p.license,"MIT");
 }else{
  assert.equal(p.kind,"save");
  assert(["CC0-1.0","CC-BY-4.0"].includes(p.license));
  assert.equal(p.url,"https://github.com/lopesdevi/h-unit-launcher/releases/download/saves/"+p.id+".zip");
 }
 if(process.argv.includes("--check-downloads")||process.argv.includes("--sign")){
  const response=await fetch(p.url,{redirect:"manual",signal:AbortSignal.timeout(15000)});
  const link=new URL(response.headers.get("location"));
  assert(link.protocol==="https:"&&["release-assets.githubusercontent.com","objects.githubusercontent.com"].includes(link.host));
  const asset=await fetch(link,{redirect:"error",signal:AbortSignal.timeout(90000)});
  assert(asset.ok);
  const digest=(await import("node:crypto")).createHash("sha256");
  let size=0;
  for await(const chunk of asset.body){size+=chunk.length;assert(size<=p.bytes);digest.update(chunk)}
  assert.equal(size,p.bytes);assert.equal(digest.digest("hex"),p.sha256);
 }
}
if(process.argv.includes("--sign")){
 const key=createPrivateKey(process.env.CATALOG_PRIVATE_PEM);
 const pub=createPublicKey(key);
 assert.equal(pub.asymmetricKeyType,"ed25519");
 assert.equal(Buffer.from(pub.export({format:"jwk"}).x,"base64url").toString("base64"),process.env.HUNIT_CATALOG_KEY);
 const signature=sign(null,bytes,key);
 assert(verify(null,bytes,pub,signature));
 mkdirSync("publish",{recursive:true});
 writeFileSync("publish/catalog.json",JSON.stringify({signature:signature.toString("base64"),payload:bytes.toString("base64")}));
}
