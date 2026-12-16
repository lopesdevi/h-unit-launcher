// Reads the central directory of a ZIP served over HTTPS with Range requests,
// so the catalog can record entry counts, unpacked size and executable paths
// without downloading or running the archive.
const signatures = { eocd: 0x06054b50, locator: 0x07064b50, eocd64: 0x06064b50, entry: 0x02014b50 };
const allowed_hosts = new Set(["github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com", "git.larpcity.xyz", "git.sixmoon.org"]);

async function resolve(url) {
  let current = new URL(url);
  for (let hop = 0; hop < 4; hop++) {
    if (current.protocol !== "https:" || !allowed_hosts.has(current.host)) throw new Error(`Host not allowed: ${current.host}`);
    const response = await fetch(current, { method: "GET", headers: { range: "bytes=0-0" }, redirect: "manual", signal: AbortSignal.timeout(20000) });
    if (response.status >= 300 && response.status < 400) {
      await response.body?.cancel();
      current = new URL(response.headers.get("location"), current);
      continue;
    }
    if (response.status !== 206) throw new Error(`Range not supported (${response.status}) for ${url}`);
    const total = Number(response.headers.get("content-range")?.split("/")[1]);
    await response.body?.cancel();
    if (!Number.isSafeInteger(total) || total <= 0) throw new Error("Missing content-range");
    return { url: current, total };
  }
  throw new Error("Too many redirects");
}

async function range(target, start, end) {
  const response = await fetch(target, { headers: { range: `bytes=${start}-${end}` }, redirect: "error", signal: AbortSignal.timeout(60000) });
  if (response.status !== 206) throw new Error(`Range request failed (${response.status})`);
  const data = Buffer.from(await response.arrayBuffer());
  if (data.length !== end - start + 1) throw new Error("Short range read");
  return data;
}

export function parse_central_directory(directory, expected_entries) {
  const entries = [];
  let offset = 0;
  while (offset < directory.length) {
    if (directory.readUInt32LE(offset) !== signatures.entry) throw new Error(`Bad central directory entry at ${offset}`);
    let compressed = directory.readUInt32LE(offset + 20);
    let size = directory.readUInt32LE(offset + 24);
    const name_length = directory.readUInt16LE(offset + 28);
    const extra_length = directory.readUInt16LE(offset + 30);
    const comment_length = directory.readUInt16LE(offset + 32);
    const name = directory.subarray(offset + 46, offset + 46 + name_length).toString("utf8");
    let extra = offset + 46 + name_length;
    const extra_end = extra + extra_length;
    while (extra + 4 <= extra_end) {
      const id = directory.readUInt16LE(extra);
      const length = directory.readUInt16LE(extra + 2);
      if (id === 0x0001) {
        let field = extra + 4;
        if (size === 0xffffffff) { size = Number(directory.readBigUInt64LE(field)); field += 8; }
        if (compressed === 0xffffffff) { compressed = Number(directory.readBigUInt64LE(field)); field += 8; }
      }
      extra += 4 + length;
    }
    entries.push({ name, size, compressed });
    offset = extra_end + comment_length;
  }
  if (expected_entries !== undefined && entries.length !== expected_entries) throw new Error("Entry count mismatch");
  return entries;
}

export async function list_remote_zip(url) {
  const { url: target, total } = await resolve(url);
  const tail_length = Math.min(total, 65557);
  const tail = await range(target, total - tail_length, total - 1);
  let eocd = -1;
  for (let i = tail.length - 22; i >= 0; i--) if (tail.readUInt32LE(i) === signatures.eocd) { eocd = i; break; }
  if (eocd < 0) throw new Error("End of central directory not found");
  let count = tail.readUInt16LE(eocd + 10);
  let size = tail.readUInt32LE(eocd + 12);
  let start = tail.readUInt32LE(eocd + 16);
  if (count === 0xffff || size === 0xffffffff || start === 0xffffffff) {
    const locator = eocd - 20;
    if (locator < 0 || tail.readUInt32LE(locator) !== signatures.locator) throw new Error("ZIP64 locator missing");
    const record_offset = Number(tail.readBigUInt64LE(locator + 8));
    const record = await range(target, record_offset, record_offset + 55);
    if (record.readUInt32LE(0) !== signatures.eocd64) throw new Error("ZIP64 record missing");
    count = Number(record.readBigUInt64LE(32));
    size = Number(record.readBigUInt64LE(40));
    start = Number(record.readBigUInt64LE(48));
  }
  if (size <= 0 || size > 64 * 1024 * 1024 || start + size > total) throw new Error("Implausible central directory");
  const directory = await range(target, start, start + size - 1);
  const entries = parse_central_directory(directory, count);
  return { total, entries, unpacked: entries.reduce((sum, entry) => sum + entry.size, 0) };
}

import { pathToFileURL } from "node:url";
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const listing = await list_remote_zip(process.argv[2]);
  console.log(JSON.stringify({ total: listing.total, count: listing.entries.length, unpacked: listing.unpacked, entries: listing.entries.slice(0, Number(process.argv[3] ?? 60)) }, null, 1));
}
