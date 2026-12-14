// Exercises the real Rust HTTP client against the real Worker code, replacing only the
// Anthropic response and the edge bindings. Covers registration (proof of work), analysis
// with schema v3, and rejection of an answer outside the offered enums.
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { once } from "node:events";
import assert from "node:assert/strict";
import worker, { Budget, analysis_schema_for, hardware_schema, model } from "../proxy/src/index.js";

let calls = 0;
let answer_override = null;
globalThis.caches = { default: { match: async () => null, put: async () => {} } };
globalThis.fetch = async (url, init) => {
  assert(String(url?.url || url).startsWith("https://api.anthropic.com/"));
  const data = JSON.parse(init.body);
  assert.equal(data.model, model);
  const hardware = JSON.parse(data.messages[0].content);
  assert.equal(hardware.cpu.name, "", "free-form CPU name removed");
  assert.equal(hardware.gpu.name, hardware.gpu.family, "GPU name replaced by family");
  assert.equal(data.output_config.format.type, "json_schema");
  const component = hardware.components.find((c) => c.status !== "incompatible")?.id ?? "none";
  const answer = answer_override ?? {
    component, alternatives: [], preset: "Balanced", alternative: "Performance", console_profile: "series-s", confidence: "medium", budget_percent: "75",
    tier: "intermediario", target_resolution: "1920x1080", upscaler: "none", upscaler_mode: "native", texture_quality: "medium", ray_tracing: "off",
    frame_generation: "off", bottleneck: "balanced", frame_rate_target: "60", reason_codes: ["display_matches_gpu"], recommended_tweaks: ["game_mode"],
  };
  assert(analysis_schema_for(hardware).safeParse(answer).success || answer_override, "mock answer must fit the per-request schema");
  calls++;
  return Response.json({ id: "local", type: "message", role: "assistant", model: data.model, content: [{ type: "text", text: JSON.stringify(answer) }], stop_reason: "end_turn", usage: { input_tokens: 1, output_tokens: 1 } });
};

const records = new Map();
const tx = { get: async (k) => records.get(k), put: async (k, v) => void records.set(k, structuredClone(v)), delete: async (k) => void records.delete(k) };
const ledger = new Budget({ storage: { transaction: (f) => f(tx) } }, { DAILY_LIMIT: 50, USER_LIMIT: 3 });
const budget = { get: () => ledger, idFromName: (x) => x };
const env = { ANTHROPIC_API_KEY: "local-test-only", TOKEN_SECRET: "contract-test-secret-0123456789abcdef", RATE_LIMITER: { limit: () => ({ success: true }) }, BUDGET: budget };
let registrations = 0;
const server = createServer(async (req, res) => {
  try {
    const chunks = [];
    for await (const b of req) chunks.push(b);
    const body = Buffer.concat(chunks);
    if (req.url === "/v1/analyze") {
      const payload = hardware_schema.parse(JSON.parse(body));
      assert(!hardware_schema.safeParse({ ...payload, query: "test" }).success);
    }
    if (req.url === "/v1/register") registrations++;
    const result = await worker.fetch(new Request("http://localhost" + req.url, { method: req.method, body: req.method === "GET" ? undefined : body, headers: req.headers }), env, { waitUntil() {} });
    res.writeHead(result.status, { "content-type": "application/json" });
    res.end(await result.text());
  } catch (e) {
    console.error(e.message);
    res.writeHead(500);
    res.end();
  }
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
try {
  const run = async (device) => {
    const proc = spawn("cargo", ["test", "--manifest-path", "src-tauri/Cargo.toml", "--locked", "worker_contract", "--", "--ignored"], {
      stdio: "inherit",
      env: Object.fromEntries(Object.entries({ ...process.env, HUNIT_PROXY_URL: "http://127.0.0.1:" + server.address().port, HUNIT_QA_DEVICE: device }).filter(([key]) => key !== "HUNIT_CLIENT_TOKEN")),
    });
    return (await once(proc, "exit"))[0];
  };
  delete process.env.HUNIT_CLIENT_TOKEN;
  assert.equal(await run("contract-pc-1"), 0, "client accepts a valid answer");
  assert.equal(calls, 1);
  assert.equal(registrations, 1, "client registered with proof of work");
  assert.equal(await run("contract-pc-1"), 0, "fresh install on the same PC gets the stored analysis");
  assert.equal(calls, 1, "no second model call for the same PC");
  assert.equal(registrations, 2, "the reinstall registered a new token");
  answer_override = { component: "C:\\evil.exe" };
  assert.notEqual(await run("contract-pc-2"), 0, "client fails when the Worker rejects an invalid model answer");
  assert.equal(calls, 2);
  console.log("proxy contract ok");
} finally {
  server.close();
}
