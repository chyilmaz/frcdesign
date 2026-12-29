/**
 * The packaged Windows program with its real window: package.mjs <directory of the program> <empty work directory> [picture directory]
 * The requests go through the window (WebView2 debugging protocol), as those of the page do. It needs a signed-in user.
 */
import { execFileSync, spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { large } from "./robots.mjs";

const [program, base, pictures] = process.argv.slice(2).map((p) => resolve(p));
const FIXTURE = join(import.meta.dirname, "../fixtures/robot.frcdesign");
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
let port = 9300;
let failed = 0;

const check = (name, ok, detail = "") => {
  failed += !ok;
  console.log(`${ok ? "ok    " : "FAILED"} ${name}${detail === "" ? "" : `: ${typeof detail === "string" ? detail : JSON.stringify(detail)}`}`);
};
const powershell = (script) => execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim();
const helpers = (pid) => powershell(`(Get-CimInstance Win32_Process -Filter "ParentProcessId=${pid} and Name='frc-geometry.exe'").ProcessId`).split(/\s+/).filter(Boolean);
const alive = (pid) => powershell(`(Get-Process -Id ${pid} -ErrorAction SilentlyContinue).Id`) !== "";

/** Memory in MB that only these processes use: the window, the geometry processes and the web view */
function memory(pid) {
  const all = JSON.parse(powershell(`Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name | ConvertTo-Json`));
  const own = new Set([pid]);
  for (let more = true; more; ) {
    more = false;
    for (const p of all) if (own.has(p.ParentProcessId) && !own.has(p.ProcessId)) more = !!own.add(p.ProcessId);
  }
  const sum = {};
  for (const line of powershell(`Get-Process -Id ${[...own].join(",")} -ErrorAction SilentlyContinue | % { "$($_.Name)|$($_.PrivateMemorySize64)" }`).split(/\r?\n/)) {
    const [name, bytes] = line.split("|");
    sum[name] = Math.round((sum[name] ?? 0) + bytes / 1e6);
  }
  return { ...sum, total: Object.values(sum).reduce((a, b) => a + b, 0) };
}

/** Starts the program and connects to its page */
async function start(data, { args = [], browser = "", cores = 0, low = false, beside } = {}) {
  mkdirSync(data, { recursive: true });
  const began = Date.now();
  // Windows with the same data directory share one browser process, and it needs the same options
  const at = beside?.port ?? ++port;
  const flags = `--remote-debugging-port=${at} ${browser}`;
  const file = join(data, "start.json");
  const before = existsSync(file) ? readFileSync(file, "utf8") : "";
  const child = spawn(join(program, "frcdesign.exe"), args, {
    env: { ...process.env, FRC_DATA: data, WEBVIEW2_USER_DATA_FOLDER: join(data, "webview"), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: flags },
  });
  // Processes that start later inherit this limit
  if (cores) powershell(`(Get-Process -Id ${child.pid}).ProcessorAffinity = ${2 ** cores - 1}`);
  if (low) powershell(`(Get-Process -Id ${child.pid}).PriorityClass = 'Idle'`);
  const until = async (what, get, limit = 180000) => {
    for (const end = Date.now() + limit; Date.now() < end; await wait(50)) {
      const v = await Promise.resolve().then(get).catch(() => null);
      if (v) return v;
    }
    throw new Error(`not in ${limit} ms: ${what}`);
  };
  await until("first picture", () => existsSync(file) && readFileSync(file, "utf8") !== before && JSON.parse(readFileSync(file, "utf8")));
  const ms = Date.now() - began;
  const page = await until("page", async () => (await (await fetch(`http://127.0.0.1:${at}/json`)).json()).find((t) => t.type === "page" && t.id !== beside?.page));
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (socket.onopen = r));
  const open = new Map();
  const problems = [];
  let id = 0;
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) open.get(m.id)(m);
    else if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    open.set(++id, (m) => (m.error ? fail(new Error(m.error.message)) : done(m.result)));
    socket.send(JSON.stringify({ id, method, params }));
  });
  await send("Runtime.enable");
  const js = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.exception?.value ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const call = async (name, args = {}) => JSON.parse(await js(
    `window.__TAURI_INTERNALS__.invoke("request", ${JSON.stringify({ name, args })}).then((b) => new TextDecoder().decode(b))`));
  const kill = () => child.kill("SIGKILL");
  return {
    pid: child.pid, port: at, page: page.id, ms, start: JSON.parse(readFileSync(file, "utf8")), js, call, problems, kill, until,
    reload: () => js("window.readAgain?.()"),
    shot: async (name) => {
      // The window of the first start covers the robot
      await js(`document.querySelector("dialog header button, dialog [aria-label]")?.click()`);
      await wait(500);
      if (!pictures) return;
      mkdirSync(pictures, { recursive: true });
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(pictures, `${name}.png`), Buffer.from(data, "base64"));
    },
    /** The window closes as with its button */
    close: async () => {
      powershell(`(Get-Process -Id ${child.pid}).CloseMainWindow()`);
      await until("the end of the program", () => !alive(child.pid), 30000);
    },
  };
}

/** An MCP client such as Claude: it starts the program and speaks through its pipes */
function client(data) {
  const child = spawn(join(program, "frcdesign.exe"), ["mcp", data]);
  const open = new Map();
  let [id, rest, stray] = [0, "", 0];
  child.stdout.setEncoding("utf8").on("data", (d) => {
    const lines = (rest + d).split("\n");
    rest = lines.pop();
    for (const line of lines) {
      const m = JSON.parse(line);
      open.has(m.id) ? open.get(m.id)(m) : stray++;
    }
  });
  const ask = (method, params = {}) => new Promise((done, fail) => {
    open.set(++id, (m) => (m.error ? fail(new Error(m.error.message)) : done(m.result)));
    child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    setTimeout(() => fail(new Error(`${method} got no answer`)), 60000).unref();
  });
  return {
    pid: child.pid, stray: () => stray, ask,
    hello: () => ask("initialize", { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "Test ğüş", version: "1" } }),
    tool: (name, args = {}) => ask("tools/call", { name, arguments: args }),
    /** The status after the input is closed */
    end: () => new Promise((r) => (child.on("exit", r), child.stdin.end())),
  };
}

/** Shapes of the scene that give no body */
const badShapes = (app) => app.js(`(async () => {
  const get = (name, args) => window.__TAURI_INTERNALS__.invoke("request", { name, args });
  const read = async (name, args = {}) => JSON.parse(new TextDecoder().decode(await get(name, args)));
  let bad = 0;
  for (const s of (await read("scene")).shapes) await get("body", { key: s.key }).catch(() => bad++);
  return bad;
})()`);

const only = process.env.ONLY;
const home = join(base, "Öğrenci Şükrü Işık");
mkdirSync(home, { recursive: true });
const robot = join(home, "Yarış robotu.frcdesign");
cpSync(FIXTURE, robot, { recursive: true });

async function step(name, action) {
  if (only && only !== name) return;
  try {
    await action();
  } catch (e) {
    check(name, false, e.message);
  }
}

await step("directories with Turkish letters and spaces", async () => {
  const app = await start(join(home, "veri 1"), { args: [robot] });
  const state = await app.call("state");
  check("directories with Turkish letters and spaces", state.path?.endsWith("Yarış robotu.frcdesign") && (await badShapes(app)) === 0, { start_ms: app.ms, ...app.start.window });
  await wait(1500);
  await app.shot("robot");
  const about = await app.js(`(() => {
    const g = document.createElement("canvas").getContext("webgl2");
    const info = g?.getExtension("WEBGL_debug_renderer_info");
    return { renderer: info && g.getParameter(info.UNMASKED_RENDERER_WEBGL), browser: navigator.userAgent.match(/Edg\\/\\S+/)?.[0], seen: document.visibilityState };
  })()`);
  check("graphics of the window", !!about.renderer, about);

  const exports = join(home, "Dışa aktarma");
  mkdirSync(exports);
  for (const format of ["step", "stl", "3mf", "csv"]) await app.call("export", { format, path: join(exports, `robot.${format}`) });
  check("export to STEP, STL, 3MF and CSV", readdirSync(exports).length === 4 && readFileSync(join(exports, "robot.step")).subarray(0, 12).toString() === "ISO-10303-21");
  await app.call("import_step", { path: join(exports, "robot.step") });
  check("a STEP file comes back", (await badShapes(app)) === 0);

  const again = join(home, "Kayıt ğüşıöç.frcdesign");
  await app.call("save", { path: again });
  await app.call("save", { path: again });
  const saved = await app.call("state");
  await app.call("open", { path: robot });
  await app.call("open", { path: again });
  const read = await app.call("state");
  check("save twice and open again", !saved.dirty && JSON.stringify(read.document) === JSON.stringify(saved.document));

  const second = await start(join(home, "veri 1"), { args: [again], beside: app });
  check("a second window at the same time", (await badShapes(second)) === 0 && alive(app.pid), { start_ms: second.ms });
  await second.close();
  check("the first window works after the second one is closed", (await badShapes(app)) === 0);
  check("no error in the window", app.problems.length === 0, app.problems.join("; "));
  await app.close();
  check("no process stays", helpers(app.pid).length === 0);
  const warm = await start(join(home, "veri 1"));
  check("the next start", true, { start_ms: warm.ms });
  await warm.close();
});

await step("geometry process", async () => {
  const app = await start(join(home, "veri 2"), { args: [robot] });
  await badShapes(app);
  const first = helpers(app.pid);
  for (const pid of first) execFileSync("taskkill", ["/F", "/PID", pid], { stdio: "ignore" });
  const began = Date.now();
  const part = { name: "After the crash", material: "aluminium_6061", features: [{ name: "Box", type: "box", frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] }, size: [91, 47, 6], mode: "add" }] };
  await app.call("run", { command: { do: "put_part", part, place: { assembly: (await app.call("state")).document.root, transform: { at: [0, 0, 0], rotation: [0, 0, 0, 1] } } } });
  const bad = await badShapes(app);
  check("a new geometry process works after all were killed", first.length > 0 && bad === 0, { killed: first.length, bad, ms: Date.now() - began });

  // The change above is not saved
  await app.until("recovery copy", () => existsSync(join(home, "veri 2", "recovery")) && readdirSync(join(home, "veri 2", "recovery")).some((d) => existsSync(join(home, "veri 2", "recovery", d, "info.json"))), 60000);
  await wait(500);
  app.kill();
  await app.until("end", () => !alive(app.pid));
  await wait(1500);
  check("no geometry process stays after the program is killed", helpers(app.pid).length === 0);
  const next = await start(join(home, "veri 2"));
  const list = await next.call("recovery");
  await wait(1000);
  await next.shot("recovery");
  await next.call("recover", { id: list[0].id });
  const state = await next.call("state");
  check("recovery after the program is killed", state.dirty && state.document.parts.some((p) => p.name === "After the crash"), { copies: list.length });
  await next.call("save", { path: join(home, "kurtarılan.frcdesign") });
  await next.close();
});

await step("large robot", async () => {
  const app = await start(join(home, "veri 3"));
  let began = Date.now();
  await large(app.call);
  await badShapes(app);
  const build = Date.now() - began;
  began = Date.now();
  const analysis = await app.call("analysis");
  const analyse = Date.now() - began;
  const path = join(home, "büyük robot.frcdesign");
  began = Date.now();
  await app.call("save", { path });
  const save = Date.now() - began;
  check("a large robot is made", analysis.mass.mass_kg > 10, { build_ms: build, analysis_ms: analyse, save_ms: save });
  for (const format of ["step", "stl"]) {
    const file = join(home, `büyük robot.${format}`);
    began = Date.now();
    await app.call("export", { format, path: file });
    check(`the large robot goes to ${format.toUpperCase()}`, true, { ms: Date.now() - began, mb: Math.round(statSync(file).size / 1e5) / 10 });
  }
  await app.close();
  const data = join(home, "veri 4");
  for (const [name, options] of [
    ["first time", {}], ["second time", {}], ["software graphics", { browser: "--disable-gpu" }], ["one processor, first time", { cores: 1 }],
    ["two processors, low priority, software graphics, first time", { cores: 2, low: true, browser: "--disable-gpu" }],
  ]) {
    const again = await start(name.includes("first") && name !== "first time" ? join(home, `veri 4 ${name}`) : data, { args: [path], ...options });
    const frame = await again.js(`new Promise((r) => { const t = performance.now(); let n = 0; const f = () => (++n === 20 ? r(Math.round((performance.now() - t) / 20)) : requestAnimationFrame(f)); requestAnimationFrame(f); setTimeout(() => r("no pictures: the window is not shown"), 20000); })`);
    check(`a large robot opens: ${name}`, again.start.window.items > 500, { start_ms: again.ms, page_ms: again.start.window.ms, triangles: again.start.window.picture.triangles, renderer: again.start.window.picture.renderer.slice(0, 50), idle_frame_ms: frame });
    check("memory in MB", true, memory(again.pid));
    await wait(1000);
    await again.shot(`large ${name}`);
    if (name === "second time") {
      const files = readdirSync(join(data, "assets")).filter((f) => f.endsWith(".made")).length;
      check("finished parts are on the disk", files > 20 && !readdirSync(join(data, "assets")).some((f) => f.includes(".part")), `${files} files`);
      const before = helpers(again.pid).length;
      await badShapes(again);
      await again.until("the rest of the geometry processes", () => helpers(again.pid).length <= 1, 200000);
      check("geometry processes without work end", (await badShapes(again)) === 0, { before, memory: memory(again.pid) });
    }
    await again.close();
  }
});

await step("MCP", async () => {
  const data = join(home, "veri 5");
  const app = await start(data, { args: [robot] });
  const { settings } = await app.call("settings");
  await app.call("set_settings", { settings: { ...settings, mcp: true, welcomed: true } });
  await app.js("void (document.documentElement.removeAttribute('data-ready'), setTimeout(() => location.reload(), 100))");
  await app.until("page after the reload", () => app.js("document.documentElement.dataset.ready !== undefined"));
  const c = client(data);
  await c.hello();
  const { tools } = await c.ask("tools/list");
  const began = Date.now();
  const overview = await c.tool("overview");
  const ms = Date.now() - began;
  check("MCP: the program answers through pipes and opens no window", tools.length > 20 && !overview.isError && overview.content[0].text.includes("Elevator"), { tools: tools.length, overview_ms: ms });
  const picture = await c.tool("picture");
  const image = picture.content.find((x) => x.type === "image");
  check("MCP: a picture of the robot", !picture.isError && !!image, { bytes: image?.data.length, text: picture.content.find((x) => x.type === "text")?.text.slice(0, 200) });
  if (image && pictures) writeFileSync(join(pictures, "mcp picture.png"), Buffer.from(image.data, "base64"));
  const args = { name: "Levha ğüşıöç", width_mm: 200, height_mm: 100, thickness_mm: 5, holes: [{ x_mm: 20, y_mm: 20, diameter_mm: 5 }] };
  const made = await c.tool("create_plate", args);
  const names = async () => (await app.call("state")).document.parts.map((p) => p.name);
  const there = (await names()).includes(args.name);
  const undone = await c.tool("undo");
  check("MCP: a change with Turkish letters arrives in the window and is taken back", !made.isError && there && !undone.isError && !(await names()).includes(args.name), made.isError ? made.content[0].text : "");
  const before = performance.now();
  for (let i = 0; i < 50; i++) await c.tool("overview");
  check("MCP: 50 calls", c.stray() === 0, { ms_each: Math.round((performance.now() - before) / 50) });
  const setup = await app.call("mcp_setup");
  check("MCP: the text for Claude names the program", setup.command.includes("frcdesign.exe") && JSON.parse(setup.desktop).mcpServers.frcdesign.args[1] === data, setup.command);
  await app.call("save", { path: join(home, "MCP.frcdesign") });
  await app.close();
  const closed = await c.tool("overview");
  check("MCP: a closed application is a clear text", closed.isError && closed.content[0].text.includes("not open"), closed.content[0].text);
  const status = await c.end();
  check("MCP: the program ends with its client", status === 0 && !alive(c.pid), `status ${status}`);
});

console.log(failed ? `${failed} FAILED` : "all passed");
process.exit(failed ? 1 : 0);
