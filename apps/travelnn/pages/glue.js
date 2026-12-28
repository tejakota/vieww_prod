// The Pages side of travelnn's API: requests under /v1 go to the API (the
// server's Rust, in api.js), everything else to the website's files.
import makeApi from "./api.factory.js";

const QDRANT_URL = "https://917e588c-7251-4fcb-8b8b-d3610a7c9b38.us-east-1-1.aws.cloud.qdrant.io";
const MAX_BODY = 3 * 1024 * 1024;

const HEADERS = {
  "Content-Type": "application/json",
  "Cache-Control": "no-store",
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Headers": "authorization, content-type",
  "Access-Control-Allow-Methods": "GET, POST, PUT, DELETE, OPTIONS",
};
const answer = (status, body) => new Response(body || null, { status, headers: HEADERS });
const refuse = (status, error) => answer(status, JSON.stringify({ error }));

// Qdrant Cloud's REST API is on 6333, which its console leaves out.
function withPort(base) {
  const url = base.trim().replace(/\/+$/, "");
  return /\.cloud\.qdrant\.io$/.test(url) ? url + ":6333" : url;
}

async function send(method, url, key, body) {
  const headers = { "Content-Type": "application/json" };
  if (key) headers["api-key"] = key;
  const response = await fetch(url, { method, headers, body });
  return [response.status, await response.text()];
}

// The collection and its indexes have been seen to by this isolate.
let ready = false;

export default {
  async fetch(request, env) {
    const path = new URL(request.url).pathname;
    if (path !== "/v1" && !path.startsWith("/v1/")) return env.ASSETS.fetch(request);
    if (request.method === "OPTIONS") return answer(204, "");
    if (!env.QDRANT_KEY) return refuse(503, "set QDRANT_KEY in the project's settings, then upload again");
    const body = await request.text();
    if (body.length > MAX_BODY) return refuse(413, "too much to keep");
    const auth = request.headers.get("Authorization") || "";
    try {
      // An instance for this request alone: cheap, and a fault in one
      // request cannot reach another.
      const [status, text] = await makeApi().handle(
        request.method, path.slice(3), auth.startsWith("Bearer ") ? auth.slice(7) : undefined, body,
        withPort(env.QDRANT_URL || QDRANT_URL), env.QDRANT_COLLECTION || "travelnn", env.QDRANT_KEY.trim(),
        env.SERVER_SECRET ? env.SERVER_SECRET.trim() : undefined, ready, send,
      );
      if (status !== 503) ready = true;
      return answer(status, text);
    } catch (error) {
      console.error(error);
      return refuse(500, "something went wrong");
    }
  },
};
