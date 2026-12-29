/** A small MCP client: starts the program like Claude does and speaks JSON-RPC lines with it */
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

const NOW = "2026-07-28";

/** `earlier` uses the handshake of 2025-11-25 */
export async function client({ command, args }, { name = "claude-code", earlier = false } = {}) {
  const child = spawn(command, args, { stdio: ["pipe", "pipe", "inherit"] });
  const open = new Map();
  const notes = [];
  const gone = new Promise((r) => child.on("exit", r));
  createInterface({ input: child.stdout }).on("line", (line) => {
    const m = JSON.parse(line); // every line must be a message
    if (m.method) return notes.push(m);
    open.get(m.id)?.(m);
    open.delete(m.id);
  });
  let id = 0;
  const send = (m) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...m })}\n`);
  const ask = (method, params = {}) => new Promise((done, fail) => {
    const mine = ++id;
    const late = setTimeout(() => fail(new Error(`${method}: no answer in 60 s`)), 60000);
    open.set(mine, (m) => (clearTimeout(late), done(m)));
    const _meta = { "io.modelcontextprotocol/protocolVersion": NOW, "io.modelcontextprotocol/clientCapabilities": {}, "io.modelcontextprotocol/clientInfo": { name, version: "1" } };
    send({ id: mine, method, params: earlier ? params : { ...params, _meta } });
  });
  if (earlier) {
    await ask("initialize", { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name, version: "1" } });
    send({ method: "notifications/initialized" });
  }
  const tool = async (tool, args = {}) => {
    const m = await ask("tools/call", { name: tool, arguments: args });
    if (m.error) throw new Error(`${tool}: ${m.error.message}`);
    return m.result;
  };
  return {
    ask, send, tool, notes, gone,
    /** The first text of the answer as data; a tool that fails is an error */
    good: async (name, args) => {
      const r = await tool(name, args);
      if (r.isError) throw new Error(`${name}: ${r.content[0].text}`);
      const { text } = r.content[0];
      if (text === undefined) return Buffer.from(r.content[0].data, "base64");
      try {
        return JSON.parse(text);
      } catch {
        return text;
      }
    },
    close: () => (child.stdin.end(), gone),
  };
}
