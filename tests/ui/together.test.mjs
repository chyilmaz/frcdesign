/** Versions, merge, team and backup in the window. Run: node --test tests/ui/together.test.mjs */
import assert from "node:assert/strict";
import { cpSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = mkdtempSync(join(tmpdir(), "frc-together-"));
const path = join(out, "Robot.frcdesign");
let s, b;
const names = async (of = s) => (await of.call("state")).document.assemblies[0].instances.map((i) => i.name).sort();
const shot = async (name, on = b) => shots && (await wait(400), await on.shot(join(shots, `t-${name}.png`)));
const closed = (on = b) => on.until(`!document.querySelector("dialog")`);
const menu = async (name, on = b) => (await on.press("Menu", ".top"), await on.press(name, ".popup"));
const text = (what, on = b) => on.js(`document.querySelector(${JSON.stringify(what)})?.textContent ?? ""`);
const ready = (on) => on.until("document.documentElement.dataset.ready !== undefined");
const rows = (what, on = b) => on.js(`document.querySelectorAll(${JSON.stringify(what)}).length`);

const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await text(".toast")}`;
    if (shots) await b.shot(join(shots, `t-FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});

/** A small robot without the slow parts of a template */
async function robot(of) {
  await of.call("new", { name: "Robot", season: 2026 });
  const root = (await of.call("state")).document.root;
  const plate = (name, x) => of.call("run", { command: { do: "put_part", part: { name, material: "aluminium_6061", features: [{ name: "Box", type: "box", size: [120, 80, 6], frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] } }] }, place: { assembly: root, transform: { at: [x, 0, 0], rotation: [0, 0, 0, 1] } } } });
  await plate("Base plate", 0);
  await plate("Arm plate", 150);
  await plate("Old bracket", 300);
}
const instance = async (name, of = s) => (await of.call("state")).document.assemblies[0].instances.find((i) => i.name === name);
const move = async (name, by, of = s) => {
  const i = await instance(name, of);
  await of.call("move", { paths: [[i.id]], by: { at: by, rotation: [0, 0, 0, 1] }, values: {} });
};
const rename = async (name, to, of = s) => of.call("run", { command: { do: "rename", id: (await instance(name, of)).id, name: to } });
const again = async (on = b) => (await on.js("readAgain()"), await wait(100));

before(async () => {
  s = await server();
  await s.call("settings").then(({ settings }) => s.call("set_settings", { settings: { ...settings, welcomed: true } }));
  await robot(s);
  b = await browser(s.url);
  await ready(b);
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("versions need a saved project, and a note keeps one", async () => {
  await menu("Versions");
  await b.until(`document.querySelector("dialog").textContent.includes("Save the project first")`);
  await b.key("Escape");
  await closed();
  await s.call("save", { path });
  await again();
  await menu("Versions");
  await b.fill("css:form input", "Week 1", "dialog");
  await b.press("Keep this version", "dialog");
  await b.until(`document.querySelector(".list [role=option]")?.textContent.includes("Week 1")`);
  await b.press("Close", "dialog");
  await closed();
});

test("two versions are compared in words and in 3D", async () => {
  await move("Arm plate", [40, 0, 0]);
  await rename("Base plate", "Floor plate");
  await s.call("run", { command: { do: "delete", ids: [(await instance("Old bracket")).id] } });
  const part = (await s.call("state")).document.parts[0];
  part.features[0].size = [140, 80, 6];
  await s.call("run", { command: { do: "put_part", part } });
  const root = (await s.call("state")).document.root;
  await s.call("run", { command: { do: "put_part", part: { name: "New gusset", material: "steel", features: [{ name: "Box", type: "box", size: [60, 60, 3] }] }, place: { assembly: root, transform: { at: [0, 120, 0], rotation: [0, 0, 0, 1] } } } });
  await s.call("save", { path: null });
  await again();
  await menu("Versions");
  await b.press("css:.list [role=option]:nth-of-type(2)", "dialog");
  await b.until(`document.querySelectorAll(".changes li").length === 6`);
  const words = await text(".changes");
  for (const x of ["moved by 40 mm", "Name: Base plate → Floor plate", "Box: Size: 120 × 80 × 6 mm → 140 × 80 × 6 mm", "New gusset", "Old bracket"]) assert.ok(words.includes(x), `${x} is not in ${words}`);
  await shot("01-versions");
  await b.press("Show in 3D", "dialog");
  await closed();
  await b.until(`document.querySelector(".legend") && view.data.leaves.length === 4`);
  await b.js("view.fit([-1, -1.3, 1.2])");
  await shot("02-compare-3d");
  await b.press("Back to the list", ".legend");
  await b.until(`document.querySelectorAll(".changes li").length === 6`);
  assert.equal(await b.js("view.data.leaves.length"), 3);
});

test("a restored version can be undone, and work of two versions is merged", async () => {
  await b.press("Restore", "dialog");
  await closed();
  assert.deepEqual(await names(), ["Arm plate", "Base plate", "Old bracket"]);
  await b.press("Undo", ".top");
  await b.until(`document.querySelector(".left").textContent.includes("Floor plate")`);
  await s.call("redo");
  await move("Arm plate", [0, 0, 25]);
  await s.call("save", { path: null });
  await again();
  await menu("Versions");
  await b.press("css:.list [role=option]:nth-of-type(2)", "dialog");
  await b.press("Merge into the project", "dialog");
  await b.until(`document.querySelector(".question")`);
  assert.equal(await rows(".question"), 1);
  assert.match(await text(".question"), /Arm plate.*moved by 25 mm.*moved by 40 mm/);
  await shot("03-merge");
  assert.equal(await b.js(`[...document.querySelectorAll("dialog footer button")].at(-1).disabled`), true);
  await b.press("css:.sides button:last-child", "dialog");
  await b.until(`document.querySelector(".sides [aria-checked=true]")`);
  await b.press("Show in 3D", "dialog");
  await b.until(`document.querySelector(".legend")`);
  await b.press("Back to the list", ".legend");
  await b.until(`document.querySelector(".sides [aria-checked=true]")`);
  await b.press("Merge", "dialog footer");
  await closed();
  assert.deepEqual(await names(), ["Arm plate", "Floor plate", "New gusset"]);
  assert.deepEqual((await instance("Arm plate")).transform.at.map(Math.round), [190, 0, 0]);
});

test("a copy of the folder from another person is merged", async () => {
  await s.call("save", { path: null });
  const copy = join(out, "Copy.frcdesign");
  cpSync(path, copy, { recursive: true });
  const other = await server();
  await other.call("open", { path: copy });
  await rename("New gusset", "Gusset of Ada", other);
  await other.call("save", { path: null });
  other.stop();
  await again();
  await menu("Versions");
  b.answer(copy);
  await b.press("Merge another copy", "dialog");
  await b.until(`document.querySelector("dialog h2").textContent.includes("Copy.frcdesign")`);
  b.answer(null);
  await b.press("Merge", "dialog footer");
  await closed();
  assert.ok((await names()).includes("Gusset of Ada"));
});
