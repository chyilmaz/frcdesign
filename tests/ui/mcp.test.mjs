/** A real MCP client works in the open window: child process, JSON-RPC lines. Run: node --test tests/ui/mcp.test.mjs */
import assert from "node:assert/strict";
import { existsSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, temporary, wait } from "./browser.mjs";
import { client } from "./mcp.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = temporary("frc-mcp-");
let s, b, c, program;
const state = () => s.call("state");
const names = async () => (await state()).document.parts.map((p) => p.name);
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `${name}.png`)));
const keep = (name, png) => shots && writeFileSync(join(shots, `${name}.png`), png);
/** The line in the bar that says what the client does. No message comes over the picture. */
const shown = async (...texts) => {
  await b.until(`${JSON.stringify(texts)}.every((x) => document.querySelector(".works-now")?.textContent.includes(x))`);
  assert.equal(await b.js(`!!document.querySelector(".toast")`), false);
};
/** Width, height and how many colours the page finds in a picture */
const look = (png) => b.js(`(async () => { const i = new Image(); i.src = "data:image/png;base64,${png.toString("base64")}"; await i.decode();
  const c = document.createElement("canvas"); [c.width, c.height] = [i.width, i.height]; const x = c.getContext("2d"); x.drawImage(i, 0, 0);
  const d = x.getImageData(0, 0, i.width, i.height).data, n = new Map(); for (let k = 0; k < d.length; k += 4) { const q = (d[k] >> 3) << 10 | (d[k + 1] >> 3) << 5 | d[k + 2] >> 3; n.set(q, (n.get(q) ?? 0) + 1); }
  return { width: i.width, height: i.height, colours: n.size, most: Math.max(...n.values()) / (i.width * i.height) }; })()`);
const mode = (value) => b.js(`(() => { const e = [...document.querySelectorAll("dialog select")].find((x) => [...x.options].some((o) => o.value === "ask")); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
const settings = async (work) => {
  await b.press("Settings", ".top");
  await b.press("Claude", "dialog nav");
  await b.find("css:dialog[open]");
  await work();
  await b.key("Escape");
  await b.until(`!document.querySelector("dialog")`);
};

const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`document.querySelector(".toast")?.textContent ?? "no message"`)}`;
    if (shots) await b.shot(join(shots, `FAIL-mcp-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});

before(async () => {
  s = await server();
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en" } });
  await s.call("new", { name: "Robot by MCP", season: 2026 });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  await c?.close();
  await b?.close();
  s?.stop();
});

test("the person switches the connection on and gets the texts for Claude", async () => {
  await settings(async () => {
    const label = "Claude may work in the open project";
    assert.ok(!existsSync(join(s.data, "mcp.json")), "it is off at first");
    await b.press(label, "dialog");
    await b.until(`!!document.querySelector("dialog .connect .main")`);
    await b.js(`navigator.clipboard.writeText = async (t) => { window.copied = t; }`);
    await b.press("Copy the prompt", "dialog");
    const prompt = await b.until("window.copied");
    await b.js(`document.querySelectorAll("dialog details").forEach((d) => (d.open = true))`);
    await b.until(`document.querySelectorAll("dialog .copy pre").length === 2`);
    const [command, desktop] = await b.js(`[...document.querySelectorAll("dialog .copy pre")].map((x) => x.textContent)`);
    program = JSON.parse(desktop).mcpServers.frcdesign;
    assert.ok(existsSync(program.command) && command.startsWith("claude mcp add --scope user frcdesign -- ") && command.includes(program.command), command);
    assert.ok(prompt.includes(command) && prompt.includes("claude mcp list"), prompt);
    assert.ok(existsSync(prompt.match(/map of the tools: (.+?\.md)/)[1]), "the map is a file on this computer");
    await b.press("Copy", "dialog .copy");
    await b.until(`window.copied === ${JSON.stringify(command)}`);
    await b.js(`document.querySelector("dialog .copy:last-child").scrollIntoView()`);
    await shot("30-mcp-settings");
  });
});

test("a client makes a plate, places a component, takes a picture and undoes it", async () => {
  c = await client(program);
  const found = await c.ask("server/discover");
  assert.equal(found.result.supportedVersions[0], "2026-07-28");
  assert.ok((await c.ask("tools/list")).result.tools.length > 20);

  await c.good("create_plate", { name: "Shooter plate", width_mm: 240, height_mm: 120, thickness_mm: 6, z_mm: 100, holes: [{ x_mm: 20, y_mm: 20, diameter_mm: 5 }, { x_mm: 220, y_mm: 20, diameter_mm: 5 }] });
  await shown("Claude", "is editing", "Shooter plate");
  await b.until(`view.data.leaves.length === 1 && [...document.querySelectorAll(".leaf")].some((x) => x.textContent.includes("Shooter plate"))`);
  const motor = await c.good("place_component", { key: "wcp-kraken-x60", name: "Shooter motor", x_mm: 120, y_mm: 60, z_mm: 106 });
  await b.until("view.data.leaves.length === 2");

  const eye = `JSON.stringify([view.camera.position.toArray(), view.camera.quaternion.toArray(), view.controls.target.toArray(), view.camera.aspect, view.renderer.domElement.width, view.renderer.domElement.height])`;
  await wait(400);
  const camera = await b.js(eye);
  const all = await c.good("picture", { view: "iso", width: 900, height: 600 });
  keep("31-mcp-picture", all);
  const seen = await look(all);
  assert.deepEqual([seen.width, seen.height], [900, 600]);
  assert.ok(seen.colours > 20 && seen.most < 0.97, `the picture is not empty: ${JSON.stringify(seen)}`);
  const near = await c.good("picture", { view: "right", item: "Shooter motor", alone: true });
  keep("32-mcp-picture-alone", near);
  assert.ok((await look(near)).colours > 5);
  assert.notDeepEqual(near, await c.good("picture", { view: "right", item: "Shooter motor" }), "alone hides the plate");
  keep("33-mcp-picture-top", await c.good("picture", { view: "top" }));
  // A slow computer draws with fewer pixels while something changes, and with all of them a moment later
  await b.until(`${eye} === ${JSON.stringify(camera)}`).catch(async () => assert.equal(await b.js(eye), camera, "the view of the person did not move"));
  assert.equal(await b.js("view.data.leaves.filter((l) => l.hidden).length"), 0);
  const wrong = await c.tool("picture", { item: "No such thing" });
  assert.equal(wrong.isError, true);

  assert.deepEqual((await c.good("undo", { steps: 2 })).undone, ["Set Shooter motor", "Add Shooter plate"]);
  await b.until("view.data.leaves.length === 0");
  assert.deepEqual(await names(), []);
  await c.good("redo", { steps: 2 });
  await b.until("view.data.leaves.length === 2");
  assert.ok((await state()).document.assemblies[0].instances.some((i) => i.id === motor.instance));
});

test("the client knows what the person has selected, and an open edit of the person stays", async () => {
  await b.press("Shooter plate", ".left").catch(() => b.press("css:.leaf .name", ".left"));
  const { items } = await c.good("selection");
  assert.deepEqual(items.map((i) => i.name), ["Shooter plate"]);
  // The person types while the client works
  await b.js(`(() => { const e = [...document.querySelectorAll(".right input")].find((x) => x.value === "Shooter plate"); e.focus(); e.select(); })()`);
  await b.send("Input.insertText", { text: "Plate of the person" });
  await c.good("create_plate", { name: "Hopper floor", width_mm: 300, height_mm: 200, thickness_mm: 3, z_mm: 40, material: "polycarbonate" });
  await b.until("view.data.leaves.length === 3");
  assert.equal(await b.js("document.activeElement.value"), "Plate of the person");
  await b.js("document.activeElement.blur()");
  for (let i = 0; i < 60 && !JSON.stringify((await state()).document).includes("Plate of the person"); i++) await wait(50);
  const { document } = await state();
  assert.ok(JSON.stringify(document).includes("Plate of the person") && document.parts.some((p) => p.name === "Hopper floor"), "both edits are there");
  await shot("34-mcp-change");
});

test("in the mode ask me the change is a proposal in the window", async () => {
  await settings(() => mode("ask"));
  await b.until(`(async () => true)()`);
  const before = (await state()).document;
  await c.good("create_plate", { name: "Side wall", width_mm: 300, height_mm: 180, thickness_mm: 3, z_mm: 60 });
  await c.good("place_component", { key: "rev-neo-vortex", name: "Intake motor", x_mm: 40, y_mm: 60, z_mm: 80 });
  await b.until(`document.querySelectorAll(".offer li").length === 2`);
  assert.deepEqual((await state()).document, before);
  await b.press("Preview", ".offer");
  await b.until("view.data.leaves.length === 5");
  await shot("35-mcp-proposal");
  // The picture of the client is its draft, and the preview of the person stays
  keep("36-mcp-proposal-picture", await c.good("picture", { item: "Side wall" }));
  assert.equal(await b.js("view.data.leaves.length"), 5);
  await b.press("Accept", ".offer");
  await b.until(`!document.querySelector(".offer")`);
  assert.ok((await names()).includes("Side wall"));
  await c.good("create_plate", { name: "Not wanted", width_mm: 30, height_mm: 18, thickness_mm: 3 });
  await b.press("Discard", ".offer");
  await b.until(`!document.querySelector(".offer")`);
  const text = (await c.tool("overview")).content.map((x) => x.text).join("\n");
  assert.ok(text.includes("The person rejected your proposal") && !text.includes("Not wanted"));
  await settings(() => mode("direct"));
});

test("a client with the earlier protocol builds a robot with calls only", async () => {
  await s.call("new", { name: "Robot by MCP", season: 2026 });
  await b.js("readAgain()");
  const old = await client(program, { name: "claude-ai", earlier: true });
  const { examples } = await old.good("list_templates");
  assert.ok(examples.length >= 4);
  await old.good("build_template", { template: "swerve_chassis", length_mm: 700, width_mm: 700, module: "sds-mk4i", motor: "wcp-kraken-x60" });
  await old.good("build_template", { template: "elevator", height_mm: 800, width_mm: 440, travel_mm: 600, base_z_mm: 110, x_mm: -40 });
  await old.good("build_template", { template: "arm", length_mm: 420, pivot_z_mm: 520, x_mm: 60, min_deg: -20, max_deg: 80 });
  for (const [name, y] of [["Shooter left", 126], ["Shooter right", -120]])
    await old.good("create_plate", { name, width_mm: 260, height_mm: 160, thickness_mm: 6, x_mm: -330, y_mm: y, z_mm: 115, corner_radius_mm: 8, holes: [[20, 20], [240, 20], [20, 140], [240, 140]].map(([x_mm, y_mm]) => ({ x_mm, y_mm, diameter_mm: 5 })) });
  // The plates stand up: a quarter turn about X
  for (const id of ["Shooter left", "Shooter right"]) await old.good("move_instance", { id, rotate_axis: "x", rotate_deg: 90 });
  await old.good("place_component", { key: "wcp-kraken-x60", name: "Shooter motor", x_mm: -200, y_mm: 15, z_mm: 195, axis: "y" });
  await old.good("set_mechanism", { name: "Lift", type: "elevator", motor: "wcp-kraken-x60", motors: 2, ratio: 9, spool_diameter_mm: 45, load_kg: 8, travel_mm: 600, stages: 1 });
  assert.equal((await old.good("simulate_mechanism", { id: "Lift" })).reached_end, true);
  await old.good("remember", { title: "Shooter", text: "Two plates of 6 mm with 240 mm between them, to test the size." });
  const robot = await old.good("overview");
  assert.ok(robot.assemblies.length >= 4 && robot.mechanisms.length >= 2, `${robot.assemblies.length} assemblies, ${robot.mechanisms.length} mechanisms`);
  const { mass_kg, parts_list } = await old.good("analysis");
  assert.ok(mass_kg > 10 && parts_list.length > 8);
  const { largest } = await old.good("find_overlaps");
  assert.deepEqual(largest.filter((x) => /Shooter/.test(x.a + x.b)).map((x) => [x.a, x.b, x.shared_mm3]), []);
  const picture = await old.good("picture", { view: "iso_back", width: 1400, height: 1000 });
  keep("37-mcp-robot", picture);
  const seen = await look(picture);
  assert.ok(seen.colours > 25 && seen.most < 0.9, JSON.stringify(seen));
  keep("38-mcp-robot-right", await old.good("picture", { view: "right" }));
  const path = join(out, "robot.step");
  await old.good("export", { format: "step", path });
  assert.ok(statSync(path).size > 1e5);
  await old.good("save", { path: join(out, "robot.frcdesign") });
  await b.until(`!document.querySelector(".top h1 i")`); // the mark for changes that are not saved
  await b.js("view.fit([-1,1.2,0.8])");
  await b.press("Log", ".bottom .tabs");
  await b.until(`document.querySelector(".log").textContent.includes("Claude AI: export")`);
  await shot("39-mcp-robot-window");
  await old.close();
});

test("many calls at once are answered in order, and a cancelled one gets no answer", async () => {
  const start = (await state()).document.notes.length;
  const all = Array.from({ length: 12 }, (_, i) => c.tool("remember", { title: `n${i}`, text: "x" }));
  c.send({ id: 9001, method: "tools/call", params: { name: "remember", arguments: { title: "stopped", text: "x" }, _meta: { "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {} } } });
  c.send({ method: "notifications/cancelled", params: { requestId: 9001 } });
  await Promise.all(all);
  const notes = (await state()).document.notes.slice(start).map((n) => n.name);
  assert.deepEqual(notes.filter((n) => n !== "stopped"), Array.from({ length: 12 }, (_, i) => `n${i}`));
});

test("the texts are there in Turkish", async () => {
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, language: "tr", theme: "dark", mcp_ask: true } });
  await b.js("location.reload()");
  await wait(300);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await c.good("create_plate", { name: "Yan duvar", width_mm: 30, height_mm: 18, thickness_mm: 3 });
  await b.until(`document.querySelector(".offer")?.textContent.includes("öneriyor")`);
  await b.press("Ayarlar", ".top");
  await b.press("Claude", "dialog nav");
  await b.until(`!!document.querySelector("dialog .connect .main")`);
  await shot("40-mcp-settings-turkish");
  assert.deepEqual(await b.js("[...missing]"), []);
  await b.key("Escape");
  assert.deepEqual(b.problems, []);
});

test("a closed application is explained, and the process ends with its input", async () => {
  s.stop("SIGKILL");
  await wait(300);
  const r = await c.tool("overview");
  assert.ok(r.isError && r.content[0].text.includes("FRCDesign is not open"), r.content[0].text);
  assert.equal(await Promise.race([c.close(), wait(3000).then(() => "late")]), 0);
});
