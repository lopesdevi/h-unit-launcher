// Validates catalog/catalog.json (the Rust client applies the same rules again), checks
// remote origins on demand, signs it and verifies published envelopes.
//
//   node scripts/catalog.mjs                       structure only
//   node scripts/catalog.mjs --check-downloads     hash PresentMon/save packages, compare component
//                                                  digests with the GitHub API and ZIP listings
//   node scripts/catalog.mjs --sign                write publish/catalog.json (needs CATALOG_PRIVATE_PEM)
//   node scripts/catalog.mjs --verify-envelope F   verify a signed envelope with HUNIT_CATALOG_KEY
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { sign, verify, createPrivateKey, createPublicKey, createHash } from "node:crypto";
import assert from "node:assert/strict";
import { list_remote_zip } from "./zip-remote.mjs";

const hex64 = /^[a-f0-9]{64}$/;
const arts = ["engine", "station", "summit", "city", "archive", "memory", "gpu"];

export function check_catalog(bytes) {
  assert(bytes.length < 512 * 1024, "catalog too large");
  const catalog = JSON.parse(bytes);
  const { schema, version, published, entries, packages = [], components = [], dependencies = [], graphics = [] } = catalog;
  assert.equal(schema, 3);
  assert(Number.isInteger(version) && version > 0);
  assert.match(published, /^\d{4}-\d{2}-\d{2}$/);
  assert(entries.length > 0 && entries.length <= 64);
  assert.equal(new Set(entries.map((p) => p.name)).size, entries.length);
  for (const { name, art, settings: { fps, sync, latency } } of entries) {
    assert(name && arts.includes(art));
    assert(Number.isInteger(fps) && fps >= 24 && fps <= 360 && [-1, 0, 1].includes(sync) && [0, 1, 2, 3].includes(latency));
  }
  assert.equal(new Set(packages.map((p) => p.id)).size, packages.length);
  for (const p of packages) {
    assert(/^[a-z0-9.-]{1,64}$/.test(p.id) && hex64.test(p.sha256));
    assert(Number.isSafeInteger(p.bytes) && p.bytes > 0 && p.bytes <= 134217728);
    if (p.kind === "presentmon") {
      assert(/^\d+\.\d+\.\d+$/.test(p.version));
      assert.equal(p.url, `https://github.com/GameTechDev/PresentMon/releases/download/v${p.version}/PresentMon-${p.version}-x64.exe`);
      assert.equal(p.license, "MIT");
    } else {
      assert.equal(p.kind, "save");
      assert(["CC0-1.0", "CC-BY-4.0"].includes(p.license));
      assert.equal(p.url, `https://github.com/lopesdevi/h-unit-launcher/releases/download/saves/${p.id}.zip`);
    }
  }
  const dependency_ids = new Set(dependencies.map((d) => d.id));
  assert.equal(dependency_ids.size, dependencies.length);
  for (const d of dependencies) {
    for (const f of d.files) assert(hex64.test(f.sha256), `${d.id}/${f.name}`);
    const urls = d.archive ? [d.archive] : d.files.map((f) => f.source);
    for (const url of urls) assert(/^https:\/\/(api\.nuget\.org\/v3-flatcontainer\/|github\.com\/[\w-]+\/[\w.-]+\/(releases\/download\/|raw\/[0-9a-f]{40}\/))/.test(url), url);
    if (d.archive) assert(hex64.test(d.archive_sha256));
  }
  assert.equal(new Set(components.map((c) => c.id)).size, components.length);
  for (const c of components) {
    assert.match(c.source, /^[A-Za-z0-9-]{1,39}\/[A-Za-z0-9._-]{1,100}$/);
    assert(["vodka", "vodka-rdna", "larpcity", "larp-amd", "minixs", "clancy"].includes(c.adapter), c.adapter);
    for (const id of [...c.dependencies, ...c.optional_dependencies]) assert(dependency_ids.has(id), id);
    assert(c.releases.length > 0 && c.releases.length <= 12, `${c.id} releases`);
    for (const r of c.releases) {
      assert.equal(r.url, `https://github.com/${c.source}/releases/download/${r.tag}/${r.asset}`);
      assert.equal(r.changelog, `https://github.com/${c.source}/releases/tag/${r.tag}`);
      assert(hex64.test(r.sha256) && Number.isSafeInteger(r.bytes) && r.bytes > 0);
      assert(["zip", "exe"].includes(r.format) && ["stable", "prerelease"].includes(r.channel));
      assert(r.executable.toLowerCase().endsWith(".exe") && !r.executable.includes(".."));
    }
  }
  assert.equal(new Set(graphics.map((g) => g.id)).size, graphics.length);
  for (const g of graphics) assert(arts.includes(g.art) && ["preset", "vram"].includes(g.kind), g.id);
  return catalog;
}

async function sha256_of(url, limit) {
  const response = await fetch(url, { redirect: "manual", signal: AbortSignal.timeout(15000) });
  const link = new URL(response.headers.get("location"));
  assert(link.protocol === "https:" && ["release-assets.githubusercontent.com", "objects.githubusercontent.com"].includes(link.host));
  const asset = await fetch(link, { redirect: "error", signal: AbortSignal.timeout(90000) });
  assert(asset.ok);
  const digest = createHash("sha256");
  let size = 0;
  for await (const chunk of asset.body) { size += chunk.length; assert(size <= limit); digest.update(chunk); }
  return { size, sha256: digest.digest("hex") };
}

async function check_origins(catalog) {
  for (const p of catalog.packages) {
    const { size, sha256 } = await sha256_of(p.url, p.bytes);
    assert.equal(size, p.bytes);
    assert.equal(sha256, p.sha256, p.id);
  }
  const headers = { accept: "application/vnd.github+json", ...(process.env.GITHUB_TOKEN ? { authorization: `Bearer ${process.env.GITHUB_TOKEN}` } : {}) };
  for (const c of catalog.components) {
    for (const r of c.releases) {
      const release = await (await fetch(`https://api.github.com/repos/${c.source}/releases/tags/${encodeURIComponent(r.tag)}`, { headers })).json();
      const asset = release.assets?.find((a) => a.name === r.asset);
      assert(asset, `${c.id} ${r.tag}: asset missing upstream`);
      assert.equal(asset.digest, `sha256:${r.sha256}`, `${c.id} ${r.tag}: digest changed upstream`);
      assert.equal(asset.size, r.bytes);
      if (r.format === "zip") {
        const listing = await list_remote_zip(r.url);
        assert.equal(listing.entries.length, r.entries, `${c.id} ${r.tag}: entries`);
        assert.equal(listing.unpacked, r.unpacked_bytes, `${c.id} ${r.tag}: unpacked size`);
        assert(listing.entries.some((e) => e.name === r.executable), `${c.id} ${r.tag}: ${r.executable}`);
      }
      console.log(`ok ${c.id} ${r.version}`);
    }
  }
}

function public_key_base64(key) {
  return Buffer.from(key.export({ format: "jwk" }).x, "base64url").toString("base64");
}

const args = process.argv.slice(2);
if (args.includes("--verify-envelope")) {
  const file = args[args.indexOf("--verify-envelope") + 1];
  const envelope = JSON.parse(readFileSync(file, "utf8"));
  const key = createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: Buffer.from(process.env.HUNIT_CATALOG_KEY ?? "", "base64").toString("base64url") }, format: "jwk" });
  const payload = Buffer.from(envelope.payload, "base64");
  assert(verify(null, payload, key, Buffer.from(envelope.signature, "base64")), "invalid catalog signature");
  check_catalog(payload);
  console.log("envelope ok");
} else {
  const bytes = readFileSync("catalog/catalog.json");
  const catalog = check_catalog(bytes);
  if (args.includes("--check-downloads") || args.includes("--sign")) await check_origins(catalog);
  if (args.includes("--sign")) {
    const key = createPrivateKey(process.env.CATALOG_PRIVATE_PEM);
    const pub = createPublicKey(key);
    assert.equal(pub.asymmetricKeyType, "ed25519");
    assert.equal(public_key_base64(pub), process.env.HUNIT_CATALOG_KEY, "public key does not match HUNIT_CATALOG_KEY");
    const signature = sign(null, bytes, key);
    assert(verify(null, bytes, pub, signature));
    mkdirSync("publish", { recursive: true });
    writeFileSync("publish/catalog.json", JSON.stringify({ signature: signature.toString("base64"), payload: bytes.toString("base64") }));
    console.log(`signed catalog version ${catalog.version}`);
  }
}
