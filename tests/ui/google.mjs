/** A small server that answers like the parts of Google that a backup needs. It is not Google: it only has the documented form
 *  of the requests (OAuth 2 for desktop applications with PKCE, and Drive v3). */
import { createHash, randomUUID } from "node:crypto";
import { createServer } from "node:http";

export async function google() {
  const g = { files: new Map(), refresh: new Set(), access: new Set(), logins: new Map(), requests: [], allow: true, off: false };
  const http = createServer(async (q, r) => {
    const url = new URL(q.url, "http://x");
    const parts = [];
    for await (const p of q) parts.push(p);
    const body = Buffer.concat(parts);
    const answer = (status, v) => (r.writeHead(status, { "content-type": "application/json" }), r.end(JSON.stringify(v)));
    g.requests.push(`${q.method} ${url.pathname}`);
    if (g.off) return answer(503, { error: { message: "off" } });
    if (url.pathname === "/o/oauth2/v2/auth") {
      const p = Object.fromEntries(url.searchParams);
      const right = p.scope === "https://www.googleapis.com/auth/drive.file" && p.code_challenge_method === "S256" && p.response_type === "code" && p.access_type === "offline";
      if (!right || !p.redirect_uri.startsWith("http://127.0.0.1:")) return answer(400, { error: "invalid_request" });
      const code = `4/${randomUUID()}+x`;
      g.logins.set(code, p);
      const more = g.allow ? { code, state: p.state } : { error: "access_denied", state: p.state };
      // Something else can come to the same address first
      await fetch(`${p.redirect_uri}/favicon.ico`);
      await fetch(`${p.redirect_uri}/?state=wrong&code=wrong`);
      return (r.writeHead(302, { location: `${p.redirect_uri}/?${new URLSearchParams(more)}` }), r.end());
    }
    if (url.pathname === "/token") {
      const p = Object.fromEntries(new URLSearchParams(body.toString()));
      const give = (more) => {
        const access = randomUUID();
        g.access.add(access);
        answer(200, { access_token: access, expires_in: 3600, token_type: "Bearer", ...more });
      };
      if (p.grant_type === "refresh_token") return g.refresh.has(p.refresh_token) && p.client_secret === "part two" ? give({}) : answer(400, { error: "invalid_grant" });
      const login = g.logins.get(p.code);
      g.logins.delete(p.code);
      const proof = createHash("sha256").update(p.code_verifier ?? "").digest("base64url");
      if (!login || login.code_challenge !== proof || login.redirect_uri !== p.redirect_uri || login.client_id !== p.client_id) return answer(400, { error: "invalid_grant", error_description: "wrong proof" });
      const refresh = randomUUID();
      g.refresh.add(refresh);
      return give({ refresh_token: refresh });
    }
    if (url.pathname === "/revoke") return (g.refresh.delete(new URLSearchParams(body.toString()).get("token")), answer(200, {}));
    if (!g.access.has((q.headers.authorization ?? "").replace("Bearer ", ""))) return answer(401, { error: { message: "wrong token" } });
    const make = (about, data) => {
      const f = { id: randomUUID(), trashed: false, ...about, size: String(data.length), data };
      g.files.set(f.id, f);
      return answer(200, { id: f.id, size: f.size });
    };
    if (url.pathname === "/upload/drive/v3/files") {
      const line = q.headers["content-type"].match(/^multipart\/related; boundary=(.+)$/)[1];
      const text = body.toString("latin1");
      const [, first, second] = text.split(`--${line}`);
      const inside = (p) => p.slice(p.indexOf("\r\n\r\n") + 4, -2);
      return make(JSON.parse(Buffer.from(inside(first), "latin1").toString()), Buffer.from(inside(second), "latin1"));
    }
    if (url.pathname === "/drive/v3/files" && q.method === "POST") return make(JSON.parse(body), Buffer.alloc(0));
    if (url.pathname === "/drive/v3/files") {
      const query = url.searchParams.get("q");
      const get = (r) => query.match(r)?.[1];
      const [name, kind, parent, project] = [get(/name = '([^']*)'/), get(/mimeType = '([^']*)'/), get(/'([^']*)' in parents/), get(/key='project' and value='([^']*)'/)];
      const all = [...g.files.values()].filter((f) => !f.trashed && (!name || f.name === name) && (!kind || f.mimeType === kind) && (!parent || f.parents?.includes(parent)) && (!project || f.appProperties?.project === project));
      // Pages of two, so the next page is used
      const from = +(url.searchParams.get("pageToken") || 0);
      return answer(200, { files: all.slice(from, from + 2).map(({ data, ...f }) => f), ...(all.length > from + 2 && { nextPageToken: String(from + 2) }) });
    }
    const file = g.files.get(url.pathname.split("/").at(-1));
    if (!file) return answer(404, { error: { message: "no file" } });
    if (q.method === "PATCH") return (Object.assign(file, JSON.parse(body)), answer(200, { id: file.id }));
    r.writeHead(200, { "content-type": "application/octet-stream" });
    r.end(file.data);
  });
  await new Promise((done) => http.listen(0, "127.0.0.1", done));
  return Object.assign(g, { url: `http://127.0.0.1:${http.address().port}`, stop: () => (http.closeAllConnections(), http.close()) });
}
