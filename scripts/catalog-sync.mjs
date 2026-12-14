// Refreshes the release list of every component in catalog/catalog.json from the
// GitHub Releases API of its authorized source. Digests come from the API's `digest`
// field (computed by GitHub); entry counts, unpacked size and the executable path come
// from the archive's central directory. Nothing is downloaded in full or executed.
//
//   node scripts/catalog-sync.mjs            preview changes
//   node scripts/catalog-sync.mjs --write    update catalog/catalog.json and bump its version
import { readFileSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { list_remote_zip } from "./zip-remote.mjs";

const catalog_path = "catalog/catalog.json";
const sources = JSON.parse(readFileSync("catalog/sources.json", "utf8"));
const catalog = JSON.parse(readFileSync(catalog_path, "utf8"));

function github_token() {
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

let changed = false;
// Release lists differ from catalog/catalog.json as committed (and as embedded in the build).
let releases_changed = false;
for (const source of sources) {
  const component = catalog.components.find((item) => item.id === source.id);
  if (!component) throw new Error(`catalog/catalog.json has no component ${source.id}`);
  if (component.source !== source.source) throw new Error(`Source mismatch for ${source.id}`);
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
