import {readFileSync,existsSync} from "node:fs";
import {test} from "node:test";
import assert from "node:assert/strict";
import vm from "node:vm";

class Element{
  constructor(tag){this.tag=tag;this.nodeType=1;this.children=[]}
  setAttribute(k,v){this[k]=v}
  addEventListener(k,v){this[k]=v}
  append(child){this.children.push(child)}
  get firstChild(){return this.children[0]}
  get text(){return this.children.map(c=>c.text).join(" ")}
}
const document={createElement:t=>new Element(t),createTextNode:text=>({text}),createElementNS:(_,t)=>new Element(t)};
const context=vm.createContext({document,window:{__TAURI__:{core:{},event:{},window:{getCurrentWindow:()=>({})}}}});
const source=readFileSync("src/studio.js","utf8")+"\n"+readFileSync("src/app.js","utf8").split("start().catch")[0];
const {desk,state,renderers,render_saves}=vm.runInContext(source+"\n;({desk,state,renderers,render_saves})",context);
desk.catalog=JSON.parse(readFileSync("catalog/presets.json"));
state.overview={games:[],hardware:{gpus:[],memory:{total_mb:16384},display:{refresh_hz:60,width:1920,height:1080},system:{},cpu:{}}};
state.analysis={tier:"intermediario",target_resolution:"1920x1080",frame_rate_target:60,reason_codes:[],recommended_tweaks:[]};
const game={name:"Local",id:"abc",active_profile:"a",profiles:[{id:"a",name:"Principal"}],executable:"local.exe",save_directories:[]};
function read(view){
 state.view=view;
 const content=renderers[view]();
 return [content].flat(4).filter(Boolean).map(el=>el.text).join(" ");
}
test("empty navigation",()=>{
 for(const key of Object.keys(renderers))assert.ok(read(key).length,key);
 for(const item of desk.catalog.entries)assert.ok(read("presets").includes(item.name));
});
test("builds and presets",()=>{
 state.overview.games=[game];
 assert.match(read("saves"),/Configurar pastas/);
 assert.match(read("about"),/Reduzir movimento/);
 desk.game=game.id;
 desk.data={builds:[{path:"local.exe",architecture:"x64",sha256:"a".repeat(64),added:1000}],profiles:{a:[{settings:{fps:60,latency:1,sync:0},created:1000}]}};
 assert.match(read("builds"),/Verificar/);
 assert.match(read("presets"),/Low VRAM\s+· Sugerido/);
 state.overview.hardware.primary_gpu={vram_mb:8192,integrated:false};
 const presets=read("presets");
 assert.match(presets,/Balanced\s+· Sugerido/);
 assert.match(presets,/Reverter/);
 for(const item of desk.catalog.entries)assert.ok(existsSync("src/assets/"+item.art+".webp"));
});
test("save details",()=>{
 state.backups=[{name:"Test",checksum:"a".repeat(64),created_at:1000,bytes:12}];
 assert.match(render_saves(game).text,/aaaaaaaaaaaaaaaa/);
});
