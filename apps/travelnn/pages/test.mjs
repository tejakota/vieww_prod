// The translated API against a small in-memory stand-in for Qdrant, with
// bodies big enough to make memory grow again and again, many at once.
//   sh build.sh && node test.mjs
import worker from "./build/worker.mjs";
const points = new Map(); let made = false;
const json = (status, body) => new Response(JSON.stringify(body), { status });
globalThis.fetch = async (url, { method, body }) => {
  const path = new URL(url).pathname.replace(/^\/collections\/[^/]+/, ""), ask = body && JSON.parse(body);
  await new Promise(r => setTimeout(r, Math.random() * 3));
  if (path === "") { if (method === "GET") return made ? json(200, { result: {} }) : json(404, {}); made = true; return json(200, {}); }
  if (path === "/index") return json(200, {});
  if (path === "/points" && method === "POST") return json(200, { result: ask.ids.filter(i => points.has(i)).map(i => ({ payload: points.get(i) })) });
  if (path === "/points") { for (const p of ask.points) { const now = points.get(p.id); const want = ask.update_filter?.must[0].match.value;
    if (ask.update_mode === "insert_only" && now) continue; if (ask.update_mode === "update_only" && (!now || now.rev !== want)) continue; points.set(p.id, p.payload); } return json(200, {}); }
  if (path === "/points/delete") { ask.points.forEach(i => points.delete(i)); return json(200, {}); }
  throw new Error("unexpected " + path);
};
const env = { QDRANT_URL: "https://test.aws.cloud.qdrant.io", QDRANT_KEY: "k", QDRANT_COLLECTION: "test", ASSETS: { fetch: () => new Response("site") } };
const call = async (method, path, token, body) => { const r = await worker.fetch(new Request("https://x" + path, { method, headers: token ? { Authorization: "Bearer " + token } : {}, body: body && JSON.stringify(body) }), env); return [r.status, await r.text()]; };
const same = (a, b, what) => { if (a !== b) { console.error(`${what}: ${String(a).slice(0, 200)} is not ${String(b).slice(0, 80)}`); process.exit(1); } };
same((await call("GET", "/"))[1], "site", "files");
same((await call("GET", "/v1/health"))[0], 200, "health");
const unset = async (without) => { const { [without]: _, ...rest } = env; const r = await worker.fetch(new Request("https://x/v1/health"), rest); return `${r.status} ${JSON.parse(await r.text()).error}`; };
for (const name of ["QDRANT_URL", "QDRANT_KEY", "QDRANT_COLLECTION"]) same(await unset(name), `503 set ${name} in the project's settings, then upload again`, "without " + name);
export { call, same, points };
if (process.argv[1].endsWith("test.mjs")) {
  const b64 = n => Buffer.alloc(n, 7).toString("base64url");
  const people = await Promise.all([...Array(6)].map(async (_, i) => {
    const username = "person" + i, auth = b64(32);
    const made = await call("POST", "/v1/accounts", null, { username, salt: b64(16), auth, cost: { memory_kib: 8192, passes: 1 } });
    same(made[0], 201, "register " + made[1]);
    const session = await call("POST", "/v1/sessions", null, { username, auth });
    same(session[0], 200, "login " + session[1]);
    return JSON.parse(session[1]).token;
  }));
  // Sizes up and down, everybody at once: buffers move while others wait.
  for (let round = 0; round < 12; round++) await Promise.all(people.map(async (token, i) => {
    const blob = String.fromCharCode(97 + i).repeat(1000 + ((round * 7 + i * 13) % 17) * 60000);
    const put = await call("PUT", "/v1/vault", token, { version: round, blob });
    same(put[0], 200, "put " + put[1]);
    const got = JSON.parse((await call("GET", "/v1/vault", token))[1]);
    same(got.blob, blob, "blob"); same(got.version, round + 1, "version");
  }));
  same((await call("GET", "/v1/vault", "nonsense"))[0], 401, "bad token");
  console.log("ok: 6 people, 72 writes read back whole");
}
