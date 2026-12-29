/** The real application with its own window: mcp_app.mjs <program> <geometry program> [prompt for the program `claude`]
 *  The window opens on the screen for some seconds. With a prompt, Claude Code works in it with the account of the user. */
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { wait } from "./browser.mjs";
import { client } from "./mcp.mjs";

const [program, geometry, prompt] = process.argv.slice(2);
const data = mkdtempSync(join(tmpdir(), "frc app data ")); // with spaces, as in "Application Support"
writeFileSync(join(data, "settings.json"), JSON.stringify({ welcomed: true, language: "en", mcp: true }));
const app = spawn(resolve(program), [], { env: { ...process.env, FRC_DATA: data, FRC_GEOMETRY: resolve(geometry) }, stdio: "inherit" });
const start = { command: resolve(program), args: ["mcp", data] };
try {
  for (let i = 0; i < 200 && !existsSync(join(data, "start.json")); i++) await wait(100);
  assert.ok(existsSync(join(data, "start.json")), "the window started");
  const c = await client(start, { earlier: true });
  await c.good("create_plate", { name: "Plate", width_mm: 200, height_mm: 100, thickness_mm: 5 });
  const began = Date.now();
  const png = await c.good("picture", {});
  console.log(`picture: ${png.length} bytes in ${Date.now() - began} ms`);
  assert.equal(png.subarray(1, 4).toString(), "PNG");
  if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, "41-mcp-application.png"), png);
  await c.good("selection");
  assert.deepEqual((await c.good("undo")).undone, ["Add Plate"]);
  if (prompt) {
    const config = join(data, "claude.json");
    writeFileSync(config, JSON.stringify({ mcpServers: { frcdesign: start } }));
    const r = spawnSync("claude", ["-p", prompt, "--mcp-config", config, "--strict-mcp-config", "--allowedTools", "mcp__frcdesign", "--max-turns", "15"], { encoding: "utf8", timeout: 300000, cwd: data, stdio: ["ignore", "pipe", "pipe"] });
    console.log("claude:", r.status, r.stdout, r.stderr);
    const { parts, assemblies } = await c.good("overview");
    console.log(JSON.stringify({ parts: parts.map((p) => p.name), instances: assemblies.flatMap((a) => a.instances.map((i) => i.name)) }));
    if (process.env.SHOTS) writeFileSync(join(process.env.SHOTS, "42-mcp-claude.png"), await c.good("picture", {}));
  }
  assert.equal(await c.close(), 0);
  console.log("the application works with a client");
} finally {
  app.kill();
}
