/** A small server that answers like the parts of the REST API of Onshape that a transfer needs. It is not Onshape: it only has
 *  the documented form of the requests (API keys with Basic authorization, translations, external data). */
import { createServer } from "node:http";

const id = (n) => n.toString(16).padStart(24, "0");
export const ID = { document: id(1), space: id(2), parts: id(3), assembly: id(4), drawing: id(5), made: id(6) };

export async function onshape() {
  const o = { requests: [], files: {}, sent: null, about: null, state: "DONE", free: true, limit: 0, elsewhere: [] };
  const polls = new Map();
  // Another host, like the one that keeps the files; the key must not come here
  const store = createServer((q, r) => (o.elsewhere.push(q.headers.authorization ?? null), r.end(o.files[q.url.slice(1)])));
  await new Promise((done) => store.listen(0, "127.0.0.1", done));
  const http = createServer(async (q, r) => {
    const url = new URL(q.url, "http://x");
    const parts = [];
    for await (const p of q) parts.push(p);
    const body = Buffer.concat(parts);
    const answer = (status, v, more = {}) => (r.writeHead(status, { "content-type": "application/json", ...more }), r.end(JSON.stringify(v)));
    const path = url.pathname.replace("/api/v17", "");
    o.requests.push(`${q.method} ${path}`);
    if (q.headers.authorization !== `Basic ${Buffer.from("access:secret").toString("base64")}`) return answer(401, { message: "Unauthenticated API request" });
    if (o.limit === 429) return ((o.limit = 0), answer(429, { message: "slow" }, { "retry-after": "1" }));
    if (o.limit) return answer(o.limit, { message: "limit" });
    const at = `/documents/d/${ID.document}/w/${ID.space}`;
    if (path === `/documents/${ID.document}`) return answer(200, { id: ID.document, name: "Team robot", public: false, defaultWorkspace: { id: ID.space } });
    if (path === `${at}/elements`)
      return answer(200, [{ id: ID.parts, name: "Plates", elementType: "PARTSTUDIO" }, { id: ID.assembly, name: "Robot", elementType: "ASSEMBLY" }, { id: ID.drawing, name: "Sheet", elementType: "APPLICATION" }]);
    if (path.startsWith("/parts/")) return answer(200, o.about ?? []);
    const wants = path.match(/^\/(partstudios|assemblies)\/d\/\w+\/w\/\w+\/e\/(\w+)\/export\/step$/);
    if (wants && q.method === "POST") {
      const b = JSON.parse(body);
      if (b.storeInDocument !== false || b.stepUnit !== "MILLIMETER") return answer(400, { message: "wrong options" });
      polls.set(`t-${wants[2]}`, 0);
      return answer(200, { id: `t-${wants[2]}`, requestState: "ACTIVE" });
    }
    if (path.startsWith("/translations/t-")) {
      const t = path.slice(14);
      polls.set(t, polls.get(t) + 1);
      if (polls.get(t) < 3 || o.state === "ACTIVE") return answer(200, { id: t, requestState: "ACTIVE" });
      if (o.state === "FAILED") return answer(200, { id: t, requestState: "FAILED", failureReason: "Export failed" });
      return answer(200, { id: t, requestState: "DONE", resultExternalDataIds: [t.slice(2)], resultElementIds: [ID.made] });
    }
    if (path.startsWith(`/documents/d/${ID.document}/externaldata/`)) return (r.writeHead(307, { location: `http://127.0.0.1:${store.address().port}/${path.split("/").at(-1)}` }), r.end());
    if (path === "/documents" && q.method === "POST") {
      const b = JSON.parse(body);
      if (o.free && !b.isPublic) return answer(403, { message: "Free accounts can only create public documents" });
      return answer(200, { id: ID.document, name: b.name, defaultWorkspace: { id: ID.space } });
    }
    if (path === `/translations/d/${ID.document}/w/${ID.space}` && q.method === "POST") {
      const line = q.headers["content-type"].match(/boundary=(\S+)/)[1];
      const fields = {};
      for (const part of body.toString("latin1").split(`--${line}`).slice(1, -1)) {
        const [head, ...rest] = part.split("\r\n\r\n");
        fields[head.match(/name="(\w+)"/)[1]] = rest.join("\r\n\r\n").slice(0, -2);
      }
      o.sent = fields;
      polls.set("t-send", 0);
      return answer(200, { id: "t-send", requestState: "ACTIVE" });
    }
    answer(404, { message: "Not found" });
  });
  await new Promise((done) => http.listen(0, "127.0.0.1", done));
  // The test server takes the place of any address, so the file server must look like Onshape's own redirect target
  o.url = `http://127.0.0.1:${http.address().port}`;
  o.stop = () => (http.close(), store.close());
  return o;
}
