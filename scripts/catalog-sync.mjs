// Refreshes the release list from each authorized public forge. GitHub digests come
// from its API; LarpCity releases use the author's SHA256SUMS.txt; Sixmoon archives
// are hashed while downloaded over HTTPS. ZIP metadata is read without executing files.
//
//   node scripts/catalog-sync.mjs            preview changes
//   node scripts/catalog-sync.mjs --write    update catalog/catalog.json and bump its version
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { list_remote_zip } from "./zip-remote.mjs";

const catalog_path = "catalog/catalog.json";
const sources = JSON.parse(readFileSync("catalog/sources.json", "utf8"));
const catalog = JSON.parse(readFileSync(catalog_path, "utf8"));

function github_token() {
  if (process.argv.includes("--anonymous")) return null;
  if (process.env.GITHUB_TOKEN) return process.env.GITHUB_TOKEN;
  try {
    return execFileSync("gh", ["auth", "token"], { encoding: "utf8" }).trim();
  } catch {
    return null;
  }
}
const token = github_token();

async function api(path) {
  const response = await fetch(`https://api.github.com/${path}`, {
    headers: { accept: "application/vnd.github+json", "x-github-api-version": "2022-11-28", ...(token ? { authorization: `Bearer ${token}` } : {}) },
    signal: AbortSignal.timeout(30000),
  });
  if (!response.ok) throw new Error(`GitHub API ${response.status} for ${path}`);
  return response.json();
}

function locate(entries, wanted) {
  const files = entries.filter((entry) => !entry.name.endsWith("/"));
  if (wanted.includes("/")) return files.find((entry) => entry.name === wanted)?.name ?? null;
  const matches = files.filter((entry) => entry.name.split("/").pop().toLowerCase() === wanted.toLowerCase());
  matches.sort((left, right) => left.name.split("/").length - right.name.split("/").length);
  if (matches.length > 1 && matches[0].name.split("/").length === matches[1].name.split("/").length) throw new Error(`Ambiguous executable ${wanted}: ${matches.map((m) => m.name).join(", ")}`);
  return matches[0]?.name ?? null;
}

async function releases_for(source) {
  if (source.forge === "victory-bogdy") return victory_bogdy_releases_for(source);
  if (source.forge === "gitea") return gitea_releases_for(source);
  const pattern = new RegExp(source.asset);
  const list = await api(`repos/${source.source}/releases?per_page=30`);
  const picked = [];
  let prereleases = 0;
  for (const release of list) {
    if (release.draft) continue;
    if (source.tag && !new RegExp(source.tag).test(release.tag_name)) continue;
    const channel = release.prerelease ? "prerelease" : "stable";
    if (channel === "prerelease" && prereleases >= (source.prereleases ?? 0)) continue;
    const asset = release.assets.find((item) => pattern.test(item.name));
    if (!asset) continue;
    if (!/^sha256:[0-9a-f]{64}$/.test(asset.digest ?? "")) {
      console.warn(`skip ${source.id} ${release.tag_name}: GitHub did not publish a digest for ${asset.name}`);
      continue;
    }
    const url = `https://github.com/${source.source}/releases/download/${release.tag_name}/${asset.name}`;
    let entries = 1;
    let unpacked = asset.size;
    let executable = asset.name;
    if (source.format === "zip") {
      const listing = await list_remote_zip(url);
      if (listing.total !== asset.size) throw new Error(`Size mismatch for ${url}`);
      executable = locate(listing.entries, source.executable);
      if (!executable) {
        console.warn(`skip ${source.id} ${release.tag_name}: ${source.executable} not found in ${asset.name}`);
        continue;
      }
      entries = listing.entries.length;
      unpacked = listing.unpacked;
    }
    picked.push({
      version: release.tag_name.replace(/^v(?=\d)/, ""),
      tag: release.tag_name,
      channel,
      published: release.published_at.slice(0, 10),
      asset: asset.name,
      url,
      sha256: asset.digest.slice(7),
      bytes: asset.size,
      format: source.format,
      executable,
      entries,
      unpacked_bytes: unpacked,
      changelog: `https://github.com/${source.source}/releases/tag/${release.tag_name}`,
    });
    if (channel === "prerelease") prereleases++;
    if (picked.filter((item) => item.channel === "stable").length >= (source.keep ?? 3) && prereleases >= (source.prereleases ?? 0)) break;
  }
  return picked;
}

async function victory_bogdy_releases_for(source) {
  const host = new URL(source.host);
  if (host.protocol !== "https:" || host.host !== "git.victorybogdy.com" || source.source !== "victory-bogdy/victory-bogdy") throw new Error(`Untrusted Victory Bogdy origin`);
  const apiBase = `${host.origin}/api/v1/repos/${source.source}`;
  const catalogReleaseResponse = await fetch(`${apiBase}/releases/tags/engine-catalog`, { headers: { accept: "application/json", "user-agent": "H-Unit-Catalog-Sync" }, signal: AbortSignal.timeout(30000) });
  if (!catalogReleaseResponse.ok) throw new Error(`Victory Bogdy catalog API ${catalogReleaseResponse.status}`);
  const catalogRelease = await catalogReleaseResponse.json();
  const catalogAsset = catalogRelease.assets?.find((asset) => asset.name === "catalog.json");
  const checksumAsset = catalogRelease.assets?.find((asset) => asset.name === "catalog.json.sha256");
  if (!catalogAsset || !checksumAsset) throw new Error("Victory Bogdy engine catalog is missing its catalog or checksum asset");
  const fetchAsset = async (asset) => {
    const url = new URL(asset.browser_download_url);
    if (url.protocol !== "https:" || url.host !== host.host) throw new Error("Untrusted Victory Bogdy catalog download URL");
    const response = await fetch(url, { signal: AbortSignal.timeout(30000) });
    if (!response.ok || new URL(response.url).host !== host.host) throw new Error("Victory Bogdy catalog download failed");
    return Buffer.from(await response.arrayBuffer());
  };
  const [bytes, checksumBytes] = await Promise.all([fetchAsset(catalogAsset), fetchAsset(checksumAsset)]);
  const expected = checksumBytes.toString("utf8").trim().match(/^([a-f0-9]{64})\s+\*?catalog\.json$/i)?.[1]?.toLowerCase();
  if (!expected || createHash("sha256").update(bytes).digest("hex") !== expected) throw new Error("Victory Bogdy engine catalog SHA-256 mismatch");
  const catalog = JSON.parse(bytes.toString("utf8"));
  if (catalog.schema !== 1 || !Array.isArray(catalog.engines)) throw new Error("Unsupported Victory Bogdy engine catalog schema");
  const releases = [];
  for (const engine of catalog.engines) {
    if ((engine.channel ?? "stable") !== "stable" || !/^v\d+\.\d+\.\d+$/.test(engine.tag ?? "")) continue;
    if (!/^victory-bogdy-v\d+\.\d+\.\d+-windows-x64-x86-64-v3\.zip$/.test(engine.zip_name ?? "") || !Array.isArray(engine.parts) || engine.parts.length < 2 || engine.parts.length > 32) throw new Error(`Invalid Victory Bogdy package metadata: ${engine.tag}`);
    if (!/^[a-f0-9]{64}$/.test(engine.zip_sha256 ?? "") || !Number.isSafeInteger(engine.zip_size) || engine.zip_size <= 0) throw new Error(`Invalid Victory Bogdy ZIP digest or size: ${engine.tag}`);
    const releaseResponse = await fetch(`${apiBase}/releases/tags/${encodeURIComponent(engine.tag)}`, { headers: { accept: "application/json", "user-agent": "H-Unit-Catalog-Sync" }, signal: AbortSignal.timeout(30000) });
    if (!releaseResponse.ok) throw new Error(`Missing Victory Bogdy release ${engine.tag}`);
    const release = await releaseResponse.json();
    let total = 0;
    const parts = engine.parts.map((part, index) => {
      const name = `${engine.zip_name}.${String(index + 1).padStart(3, "0")}`;
      const published = release.assets?.find((asset) => asset.name === name);
      if (part.name !== name || !/^[a-f0-9]{64}$/.test(part.sha256 ?? "") || !Number.isSafeInteger(part.size) || part.size <= 0 || published?.size !== part.size) throw new Error(`Invalid or missing Victory Bogdy split archive part ${name}`);
      const url = new URL(published.browser_download_url);
      if (url.protocol !== "https:" || url.host !== host.host) throw new Error(`Untrusted Victory Bogdy part URL ${name}`);
      total += part.size;
      return { asset: name, sha256: part.sha256, bytes: part.size };
    });
    if (total !== engine.zip_size) throw new Error(`Victory Bogdy ZIP size mismatch: ${engine.tag}`);
    // The upstream engine catalog authenticates split files but omits ZIP entry totals. V2.6.0
    // was inspected locally; later engine builds use the bounded extractor's hard ceilings.
    const archiveLimits = engine.tag === "v2.6.0"
      ? { entries: 450, unpacked_bytes: 259033897 }
      : { entries: 50000, unpacked_bytes: 4294967296 };
    releases.push({
      version: engine.tag.slice(1), tag: engine.tag, channel: "stable", published: (engine.published || release.published_at || "").slice(0, 10),
      asset: engine.zip_name,
      url: `${host.origin}/${source.source}/releases/download/${engine.tag}/${engine.zip_name}`,
      sha256: engine.zip_sha256, bytes: engine.zip_size, format: "zip-split", executable: "victory-amd.exe",
      ...archiveLimits,
      changelog: `${host.origin}/${source.source}/releases/tag/${engine.tag}`, parts,
    });
    if (releases.length >= (source.keep ?? 3)) break;
  }
  return releases.sort((left, right) => {
    const a = left.version.split(".").map(Number);
    const b = right.version.split(".").map(Number);
    for (let i = 0; i < Math.max(a.length, b.length); i++) {
      if ((a[i] ?? 0) !== (b[i] ?? 0)) return (b[i] ?? 0) - (a[i] ?? 0);
    }
    return 0;
  });
}

async function gitea_releases_for(source) {
  const base = new URL(source.host);
  if (base.protocol !== "https:" || !["git.larpcity.xyz", "git.sixmoon.org"].includes(base.host)) throw new Error(`Untrusted forge for ${source.id}`);
  const response = await fetch(`${base.origin}/api/v1/repos/${source.source}/releases?limit=30`, {
    headers: { accept: "application/json", "user-agent": "H-Unit-Catalog-Sync" },
    signal: AbortSignal.timeout(30000),
  });
  if (!response.ok) throw new Error(`Forge API ${response.status} for ${source.source}`);
  const releases = await response.json();
  const pattern = new RegExp(source.asset);
  const picked = [];
  let prereleases = 0;
  for (const release of releases) {
    if (release.draft || (source.tag && !new RegExp(source.tag).test(release.tag_name))) continue;
    const asset = release.assets?.find((entry) => pattern.test(entry.name));
    if (!asset) continue;
    const download = new URL(asset.browser_download_url);
    if (download.protocol !== "https:" || download.host !== base.host || !download.pathname.includes("/releases/download/")) throw new Error(`Untrusted release URL for ${source.id}`);
    const channel = release.prerelease ? "prerelease" : "stable";
    if (channel === "prerelease" && prereleases >= (source.prereleases ?? 0)) continue;
    let sha256;
    if (source.checksum_asset) {
      const checksum = release.assets.find((entry) => entry.name === source.checksum_asset);
      if (!checksum) {
        console.warn(`skip ${source.id} ${release.tag_name}: missing ${source.checksum_asset}`);
        continue;
      }
      const manifestResponse = await fetch(checksum.browser_download_url, { signal: AbortSignal.timeout(30000) });
      if (!manifestResponse.ok || new URL(manifestResponse.url).host !== base.host) throw new Error(`Invalid checksum manifest for ${source.id} ${release.tag_name}`);
      const rows = (await manifestResponse.text()).split(/\r?\n/).map((line) => line.trim().match(/^([a-f0-9]{64})\s+\*?(.+?)\s*$/i)).filter(Boolean);
      sha256 = rows.find((row) => row[2] === asset.name)?.[1]?.toLowerCase();
      if (!sha256) {
        console.warn(`skip ${source.id} ${release.tag_name}: ${asset.name} has no checksum`);
        continue;
      }
    } else if (source.checksum === "download") {
      const file = await fetch(download, { signal: AbortSignal.timeout(180000) });
      if (!file.ok || new URL(file.url).host !== base.host) throw new Error(`Release download failed for ${source.id} ${release.tag_name}`);
      const digest = createHash("sha256");
      let size = 0;
      for await (const chunk of file.body) {
        size += chunk.length;
        if (size > asset.size) throw new Error(`Release size exceeded for ${source.id} ${release.tag_name}`);
        digest.update(chunk);
      }
      if (size !== asset.size) throw new Error(`Release size mismatch for ${source.id} ${release.tag_name}`);
      sha256 = digest.digest("hex");
    } else {
      throw new Error(`No checksum policy configured for ${source.id}`);
    }
    const listing = await list_remote_zip(download.href);
    if (listing.total !== asset.size) throw new Error(`Size mismatch for ${download.href}`);
    const executable = locate(listing.entries, source.executable);
    if (!executable) throw new Error(`${source.executable} not found in ${asset.name}`);
    picked.push({
      version: release.tag_name.replace(/^v(?=\d)/, ""), tag: release.tag_name, channel,
      published: (release.published_at || release.created_at).slice(0, 10), asset: asset.name,
      url: download.href, sha256, bytes: asset.size, format: source.format, executable,
      entries: listing.entries.length, unpacked_bytes: listing.unpacked,
      changelog: release.html_url,
    });
    if (channel === "prerelease") prereleases++;
    if (picked.filter((item) => item.channel === "stable").length >= (source.keep ?? 3) && prereleases >= (source.prereleases ?? 0)) break;
  }
  return picked;
}

let changed = false;
// Release lists differ from catalog/catalog.json as committed (and as embedded in the build).
let releases_changed = false;
for (const source of sources) {
  const component = catalog.components.find((item) => item.id === source.id);
  if (!component) throw new Error(`catalog/catalog.json has no component ${source.id}`);
  if (component.source !== source.source) throw new Error(`Source mismatch for ${source.id}`);
  // Manual pins have a separate review path. Never send GitHub credentials to other forges.
  if (source.pinned) { console.log(source.id + ": reviewed pins"); continue; }
  const releases = await releases_for(source);
  if (!releases.length) throw new Error(`No usable release for ${source.id}`);
  const before = JSON.stringify(component.releases);
  component.releases = releases;
  const now = JSON.stringify(component.releases);
  if (before !== now) changed = releases_changed = true;
  console.log(`${source.id}: ${releases.map((r) => `${r.version}${r.channel === "prerelease" ? "*" : ""} (${r.entries} files, ${(r.unpacked_bytes / 1048576).toFixed(1)} MiB, ${r.executable})`).join(", ")}`);
}

// Key-order independent JSON, used to compare catalogs.
function canonical(value) {
  if (Array.isArray(value)) return `[${value.map(canonical).join(",")}]`;
  if (value && typeof value === "object") return `{${Object.keys(value).sort().map((key) => `${JSON.stringify(key)}:${canonical(value[key])}`).join(",")}}`;
  return JSON.stringify(value);
}

if (process.argv.includes("--write")) {
  const today = new Date().toISOString().slice(0, 10);
  const against = process.argv.includes("--against") ? process.argv[process.argv.indexOf("--against") + 1] : null;
  if (against) {
    // Scheduled publishing: compare with the signed catalog already served. Launchers only
    // accept a strictly higher version, so a change always moves past the published one.
    const envelope = JSON.parse(readFileSync(against, "utf8"));
    const published = JSON.parse(Buffer.from(envelope.payload, "base64").toString("utf8"));
    const content = ({ version, published: date, ...rest }) => canonical(rest);
    changed = content(published) !== content(catalog);
    if (changed) {
      // A build embeds the committed version and ignores a remote catalog that is not higher,
      // so new releases must also move past the committed one.
      catalog.version = Math.max(catalog.version + (releases_changed ? 1 : 0), published.version + 1);
      catalog.published = today;
    } else {
      catalog.version = published.version;
      catalog.published = published.published;
    }
  } else if (changed) {
    catalog.version += 1;
    catalog.published = today;
  }
  writeFileSync(catalog_path, JSON.stringify(catalog, null, 2) + "\n");
  console.log(changed ? `catalog version ${catalog.version}` : `no release changes (version ${catalog.version})`);
}
