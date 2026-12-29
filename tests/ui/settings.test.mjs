/** Every setting has an effect that can be seen, search, reset, files, information and the list of projects. Run: node --test tests/ui/settings.test.mjs */
import assert from "node:assert/strict";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browser, temporary, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const dir = temporary("frc-settings-");
let s, b;
const shot = async (name) => shots && (await wait(450), await b.shot(join(shots, `${name}.png`)));
const settings = async () => (await s.call("settings")).settings;
const read = (x, id) => id.split(".").reduce((v, k) => v[k], x);
const page = async (name) => {
  if (!(await b.js(`!!document.querySelector("dialog.settings")`))) (await leave(), await b.press("Settings", ".top"));
  await b.press(name, ".settings nav");
};
const leave = async () => { while (await b.js(`!!document.querySelector("dialog[open]")`)) (await b.press("Close", "dialog"), await wait(120)); };
const row = (id) => `[data-option="${id}"]`;
/** The setting has this value in the core */
const has = async (id, value) => {
  for (let i = 0; i < 80; i++, await wait(50)) if (read(await settings(), id) === value) return wait(100);
  throw new Error(`${id} is ${read(await settings(), id)} and not ${value}`);
};
const seen = new Set();
const slide = async (id, value) => {
  await b.until(`document.querySelector('${row(id)} input')`);
  await b.js(`(() => {
    const e = document.querySelector('${row(id)} input');
    e.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, ${value});
    e.dispatchEvent(new Event("input", { bubbles: true }));
  })()`);
  await b.until(`+document.querySelector('${row(id)} input').value === ${value}`);
  await b.js(`document.querySelector('${row(id)} input').blur()`);
  await has(id, value);
};
const switchTo = async (id, value) => { await b.press("css:input", row(id)); await has(id, value); };
const number = async (id, value) => { await b.fill("css:input", String(value), row(id)); await has(id, value); };
const pick = async (id, value) => { await b.until(`document.querySelector('${row(id)} select')`); await b.choose(`${row(id)} select`, String(value)); await has(id, value); };
/** Changes a setting, waits for its effect, resets this one value, and waits until the effect is away */
const effect = async (id, change, on, off = `!(${on})`) => {
  seen.add(id);
  await b.until(off).catch(() => { throw new Error(`${id}: the effect is there before`); });
  await change();
  await b.until(on).catch(() => { throw new Error(`${id} has no effect: ${on}`); });
  await b.press("css:.back", row(id));
  await b.until(off).catch(() => { throw new Error(`${id}: the reset has no effect`); });
};
/** Colour of the picture in its corner */
const corner = `(() => { const c = document.createElement("canvas"); c.width = c.height = 1; const x = c.getContext("2d"); x.drawImage(view.renderer.domElement, -4, -4); return [...x.getImageData(0, 0, 1, 1).data.slice(0, 3)].join(); })()`;
const middle = () => b.js("(() => { const r = view.renderer.domElement.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()");
const camera = () => b.js(`(() => { const [p, t] = [view.camera.position, view.controls.target]; return { far: p.distanceTo(t), target: t.toArray(), way: p.clone().sub(t).normalize().toArray() }; })()`);
const dist = (a, c) => Math.hypot(...a.map((v, i) => v - c[i]));
const stage = async (name, season = null) => {
  await s.call("new", { name, season });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
};

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await settings()), welcomed: true, language: "en" } });
  await stage("Settings", 2026);
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.until("view.batches.length > 3");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("general: texts, colours, lines, movement, digits", async () => {
  await page("General");
  await shot("s01-general");
  const style = (what, of = "document.documentElement") => `getComputedStyle(${of}).${what}`;
  await effect("theme", () => b.press("Dark", row("theme")), `${style("getPropertyValue('--bg')")}.trim() === "#111113"`);
  await effect("look.accent", () => b.press("Teal", row("look.accent")), `${style("getPropertyValue('--accent-fill')")}.trim() === "#00807a"`);
  await effect("look.size", () => slide("look.size", 1.2), `${style("fontSize")} === "15.6px"`);
  const leaf = `document.querySelector(".leaf").getBoundingClientRect().height`;
  await effect("look.density", () => b.press("Roomy", row("look.density")), `${leaf} > 31`, `${leaf} < 27`);
  await effect("look.density", () => b.press("Compact", row("look.density")), `${leaf} < 23`, `${leaf} > 24`);
  // The browser of the tests asks for no movement
  await effect("look.motion", () => b.press("On", row("look.motion")), "view.controls.enableDamping && !view.still");
  seen.add("full");
  await switchTo("full", false);
  await b.until(`!!document.querySelector(".tools.named")`);
  await switchTo("full", true);
  await b.until(`!document.querySelector(".tools.named")`);
  await effect("language", () => pick("language", "tr"), `document.querySelector("dialog h2").textContent === "Ayarlar"`);
  await s.call("set_settings", { settings: { ...(await settings()), language: "en" } });
});

test("general: the digits and the inches of a measured length", async () => {
  await leave();
  await b.press("Measure", ".tools");
  // Two parallel sides of the frame
  const text = `document.querySelector(".center").textContent.match(/([\\d.]+ mm(?: · [\\d.]+ in)?)/)?.[1]`;
  await b.js(`view.fit([0, -1, 0.0001])`);
  await wait(300);
  const points = await b.js(`(() => {
    const r = view.renderer.domElement.getBoundingClientRect();
    const hits = [];
    for (let x = r.x + 20; x < r.right - 20 && hits.length < 2; x += 6) for (let y = r.y + 20; y < r.bottom - 20; y += 12) {
      const p = view.pick(x, y);
      if (p && !hits.some((h) => Math.abs(h[0] - x) < 150)) { hits.push([x, y]); break; }
    }
    return hits;
  })()`);
  for (const p of points) await b.click(...p);
  const first = await b.until(text);
  assert.match(first, /^\d+\.\d{3} mm$/);
  await page("General");
  await effect("decimals", () => number("decimals", 1), `/^\\d+\\.\\d mm$/.test(${text})`);
  await effect("inches", () => switchTo("inches", true), `/mm · [\\d.]+ in$/.test(${text})`);
  await leave();
  await b.press("Select", ".tools");
});

test("3D view: quality, surroundings and camera", async () => {
  await page("3D view");
  await shot("s02-view");
  const ratio = "view.renderer.getPixelRatio()";
  await effect("look.quality", () => b.press("Fast", row("look.quality")), `${ratio} === 1 && !view.stage.sun.castShadow`);
  await effect("look.resolution", () => slide("look.resolution", 0.5), `${ratio} === 1`, `${ratio} === 2`);
  // More or fewer triangles for the same picture
  await s.call("make", { id: "gear", fields: { teeth: 60 }, at: { at: [0, 0, 300], rotation: [0, 0, 0, 1] } });
  await b.js("readAgain()");
  // From some distances; the first picture after a change also draws the shadow
  const triangles = () => b.js(`[1, 2, 4, 8].reduce((sum, k) => { view.fit([-1, -1.3, 0.9]); view.camera.position.multiplyScalar(k); view.draw(); view.draw(); return sum + view.about().triangles; }, 0)`);
  const normal = await triangles();
  await b.press("Simple", row("look.detail"));
  await has("look.detail", "coarse");
  const few = await triangles();
  await b.press("Fine", row("look.detail"));
  await has("look.detail", "fine");
  const many = await triangles();
  assert.ok(few < normal && normal < many, `${few} ${normal} ${many}`);
  await b.press("css:.back", row("look.detail"));
  await has("look.detail", "");
  seen.add("look.detail");
  const edges = "view.edges.uniforms.strength.value";
  await effect("look.mode", () => pick("look.mode", "plain"), "!view.style.lines");
  await effect("look.lines", () => slide("look.lines", 0.4), `${edges} === 0.4`);
  await effect("look.shadows", () => switchTo("look.shadows", false), "!view.stage.sun.castShadow");
  await effect("look.background", () => b.press("White", row("look.background")), `${corner} === "255,255,255"`);
  await effect("look.background", () => b.press("Black", row("look.background")), `${corner} === "0,0,0"`);
  await effect("look.background", () => b.press("Plain", row("look.background")), `${corner} === "223,226,232"`);
  await effect("look.grid", () => switchTo("look.grid", false), "!view.grid.visible");
  const lines = "view.grid.children[0].geometry.attributes.position.count / 4 - 1";
  await effect("look.grid_mm", () => number("look.grid_mm", 50), `${lines} === 80`, `${lines} === 40`);
  await effect("look.axes", () => switchTo("look.axes", false), "!view.marks.children[0].visible");
  await effect("look.flat", () => switchTo("look.flat", true), "view.camera.fov === 1");
  await effect("look.angle", () => slide("look.angle", 60), "view.camera.fov === 60", "view.camera.fov === 35");
  // The dark corners change the picture at rest
  await wait(500);
  const picture = () => b.js(`view.picture([-1, -1, 0.7], null, 300, 200)`);
  const with_ = await picture();
  await switchTo("look.corners", false);
  assert.notEqual(await picture(), with_);
  await b.press("css:.back", row("look.corners"));
  await has("look.corners", true);
  assert.equal(await picture(), with_);
  seen.add("look.corners");
  await shot("s03-view-changed");
});

test("3D view: the limit of the pictures and the time of a move", async () => {
  const perSecond = () => b.js(`new Promise((done) => {
    const [first, began] = [view.frames, performance.now()];
    const turn = () => { view.invalidate(); performance.now() - began < 1000 ? requestAnimationFrame(turn) : done(view.frames - first); };
    turn();
  })`);
  const free = await perSecond();
  await pick("look.pictures_s", 15);
  const slow = await perSecond();
  assert.ok(slow >= 11 && slow <= 17 && free > 25, `${free} without a limit, ${slow} with 15`);
  await b.press("css:.back", row("look.pictures_s"));
  await has("look.pictures_s", 0);
  seen.add("look.pictures_s");

  await s.call("set_settings", { settings: { ...(await settings()), look: { ...(await settings()).look, motion: "full" } } });
  await b.js("window.before = 1; location.reload()").catch(() => {});
  await b.until("!window.before && document.documentElement.dataset.ready !== undefined && view.batches.length > 3");
  const time = () => b.js(`new Promise((done) => { window.side = -(window.side ?? 1); const began = performance.now(); view.from([0, window.side, 0.2]); const look = () => view.way ? requestAnimationFrame(look) : done(performance.now() - began); look(); })`);
  assert.ok((await time()) > 280);
  await page("3D view");
  await slide("look.travel_ms", 0);
  assert.ok((await time()) < 60);
  await slide("look.travel_ms", 800);
  const long = await time();
  assert.ok(long > 750 && long < 1400, `${long}`);
  seen.add("look.travel_ms");
  await b.press("Standard values", ".page");
  await has("look.travel_ms", 320);
  await page("General");
  await b.press("Standard values", ".page");
  await has("look.motion", "");
  await s.call("set_settings", { settings: { ...(await settings()), language: "en", full: true } });
  await b.js("location.reload()").catch(() => {});
  await wait(400);
  await b.until("document.documentElement.dataset.ready !== undefined && view.batches.length > 3");
});

test("mouse: the buttons of other programs, speeds, wheel and touchpad", async () => {
  await leave();
  const BUTTONS = { left: 1, right: 2, middle: 4 };
  const [ctrl, shift] = [2, 8];
  /** What a drag did: turn, move, near, or nothing */
  const drag = async (button, modifiers = 0) => {
    await b.js("view.fit([-1, -1.3, 0.9])");
    await wait(60);
    const [x, y] = await middle();
    const old = await camera();
    const more = { button, buttons: BUTTONS[button], modifiers };
    await b.mouse("mouseMoved", x, y, { button: "none", buttons: 0, modifiers });
    await b.mouse("mousePressed", x, y, more);
    for (let i = 1; i <= 6; i++) await b.mouse("mouseMoved", x + i * 6, y + i * 10, more);
    await b.mouse("mouseReleased", x + 36, y + 60, { button, buttons: 0, modifiers });
    await wait(60);
    const now = await camera();
    if (dist(old.way, now.way) > 0.02) return "turn";
    if (dist(old.target, now.target) > 5) return "move";
    return Math.abs(now.far / old.far - 1) > 0.02 ? "near" : "nothing";
  };
  const TABLE = {
    "": [["left", 0, "turn"], ["right", 0, "move"], ["middle", 0, "near"], ["left", shift, "move"]],
    onshape: [["left", 0, "nothing"], ["right", 0, "turn"], ["middle", 0, "move"], ["right", ctrl, "move"]],
    fusion: [["left", 0, "nothing"], ["middle", 0, "move"], ["middle", shift, "turn"], ["middle", ctrl | shift, "near"]],
    solidworks: [["middle", 0, "turn"], ["middle", ctrl, "move"], ["middle", shift, "near"]],
    blender: [["middle", 0, "turn"], ["middle", shift, "move"], ["middle", ctrl, "near"]],
  };
  for (const [name, all] of Object.entries(TABLE)) {
    await page("Mouse and touchpad");
    if (name) await pick("mouse.buttons", name);
    if (name === "onshape") await shot("s04-mouse");
    await leave();
    for (const [button, mod, want] of all) assert.equal(await drag(button, mod), want, `${name}: ${button} ${mod}`);
  }
  await page("Mouse and touchpad");
  await b.press("css:.back", row("mouse.buttons"));
  await has("mouse.buttons", "");
  seen.add("mouse.buttons");
  await effect("turn_speed", () => slide("turn_speed", 1.8), "view.controls.rotateSpeed === 1.8");
  await effect("mouse.pan_speed", () => slide("mouse.pan_speed", 2.5), "view.controls.panSpeed === 2.5");
  await effect("zoom_to_pointer", () => switchTo("zoom_to_pointer", false), "!view.controls.zoomToCursor");

  const wheel = async (deltaY, deltaX = 0, modifiers = 0) => {
    await b.js("view.fit([-1, -1.3, 0.9])");
    const [x, y] = await middle();
    const old = await camera();
    await b.send("Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX, deltaY, modifiers });
    await wait(120);
    const now = await camera();
    return { by: now.far / old.far, moved: dist(now.target, old.target) };
  };
  await leave();
  const one = (await wheel(100)).by;
  assert.ok(one > 1.02, `${one}`);
  await page("Mouse and touchpad");
  await slide("mouse.zoom_speed", 2.5);
  await leave();
  assert.ok((await wheel(100)).by > one * 1.03, "a faster wheel");
  await page("Mouse and touchpad");
  await b.press("css:.back", row("mouse.zoom_speed"));
  await switchTo("mouse.reverse", true);
  await leave();
  assert.ok((await wheel(100)).by < 0.98, "the other way");
  await page("Mouse and touchpad");
  await b.press("css:.back", row("mouse.reverse"));
  await switchTo("mouse.touchpad", true);
  await leave();
  const two = await wheel(60, 40);
  assert.ok(Math.abs(two.by - 1) < 0.001 && two.moved > 10, JSON.stringify(two));
  const pinch = await wheel(60, 0, 2);
  assert.ok(pinch.by > 1.01, JSON.stringify(pinch));
  await page("Mouse and touchpad");
  await b.press("Standard values", ".page");
  await has("mouse.touchpad", false);
  for (const id of ["mouse.zoom_speed", "mouse.reverse", "mouse.touchpad"]) seen.add(id);
});

test("work: steps, snapping, processes and memory", async () => {
  await page("Work");
  await effect("step_mm", () => number("step_mm", 4), "view.gizmo.translationSnap === 4");
  await effect("step_degrees", () => number("step_degrees", 30), "Math.abs(view.gizmo.rotationSnap - Math.PI / 6) < 1e-9");
  const magnet = `document.querySelector(".tools [aria-label^='Snap to holes']").getAttribute("aria-pressed")`;
  await effect("magnet", () => switchTo("magnet", false), `${magnet} === "false"`);
  // The button of the view is the same setting
  await leave();
  await b.press("css:[aria-label^='Snap to holes']", ".tools");
  await has("magnet", false);
  await b.press("css:[aria-label^='Snap to holes']", ".tools");
  await has("magnet", true);
  await page("Work");
  await effect("ask_delete", () => switchTo("ask_delete", false), `!document.querySelector('${row("ask_delete")} input').checked`);
  await number("processes", 2);
  assert.equal((await s.call("computer")).most_processes, 2);
  await b.press("css:.back", row("processes"));
  await has("processes", 0);
  const before = (await s.call("computer")).shapes_bytes;
  assert.ok(before > 0);
  await number("memory_mb", 20);
  assert.ok((await s.call("computer")).shapes_bytes <= Math.max(before, 20 << 20));
  await b.press("Standard values", ".page");
  await has("memory_mb", 300);
  for (const id of ["processes", "memory_mb"]) seen.add(id);
  await shot("s05-work");
});

/** Two gears in the project, the second one is joined to the first one */
const gears = async (name) => {
  await s.call("new", { name, season: null });
  for (const x of [0, 200]) await s.call("make", { id: "gear", fields: { teeth: 40 + x / 100 }, at: { at: [x, 0, 100], rotation: [0, 0, 0, 1] } });
  const d = (await s.call("state")).document;
  const [a, c] = d.assemblies.find((x) => x.id === d.root).instances;
  await s.call("run", { command: { do: "put_joint", assembly: d.root, joint: { name: "Joint", kind: "fixed", parent: a.id, child: c.id, origin: [0, 0, 0], axis: [0, 0, 1] } } });
  await b.js("readAgain()");
  await b.until(`document.querySelector("h1").textContent.includes("${name}") && document.querySelectorAll(".left .leaf .name").length > 1`);
  await b.js("view.fit([-1, -1.3, 0.9])");
};

test("a joined item is deleted without a question when the settings say so", async () => {
  const count = async () => (await s.call("state")).document.assemblies.flatMap((a) => a.instances).length;
  await leave();
  await gears("Two gears");
  await b.press("css:.leaf .name", ".left");
  b.answer(null);
  await b.key("Backspace");
  await wait(400);
  assert.equal(await count(), 2, "the question was answered with no");
  await page("Work");
  await switchTo("ask_delete", false);
  await leave();
  await b.key("Backspace");
  for (let i = 0; i < 60 && (await count()) === 2; i++) await wait(50);
  assert.equal(await count(), 1);
  await b.press("Undo", ".top");
  for (let i = 0; i < 60 && (await count()) === 1; i++) await wait(50);
  await page("Work");
  await b.press("css:.back", row("ask_delete"));
  await has("ask_delete", true);
});

test("how near a moved item must be to snap", async () => {
  await leave();
  const near = async () => {
    // The place of the tool in the search is what the settings give
    await b.key("Escape");
    await b.press("css:.leaf .name", ".left");
    await b.until("view.size");
    await b.key("m", { code: "KeyM" });
    await b.until("!!view.gizmo.object");
    const at = await b.js(`(() => { const p = view.handle.position.clone().project(view.camera); const r = view.renderer.domElement.getBoundingClientRect(); return [r.x + (p.x + 1) / 2 * r.width, r.y + (1 - p.y) / 2 * r.height]; })()`);
    await b.js("snapping.near = 0");
    await b.drag(at, [at[0] + 40, at[1] + 6], 6);
    await wait(200);
    await b.press("Undo", ".top");
    await b.key("s", { code: "KeyS" });
    return b.js("snapping.near");
  };
  const normal = await near();
  await page("Work");
  await number("magnet_px", 4);
  await leave();
  const small = await near();
  assert.ok(normal > small && small > 0, `${normal} ${small}`);
  await page("Work");
  await b.press("css:.back", row("magnet_px"));
  await has("magnet_px", 12);
  seen.add("magnet_px");
});

test("checks: by hand, by themselves, and overlaps", async () => {
  await page("Checks");
  await switchTo("check_auto", false);
  await leave();
  await b.press("Checks", ".bottom");
  await b.press("Check now", ".bottom");
  await b.until(`document.querySelectorAll(".bottom tbody tr").length > 0`);
  // The next change removes the old result
  await b.press("css:.leaf .name", ".left");
  await b.key("r", { code: "KeyR", modifiers: 8 });
  await b.press("Check now", ".bottom");
  await b.until(`document.querySelectorAll(".bottom tbody tr").length > 0`);
  await b.press("Undo", ".top");
  await page("Checks");
  await b.press("css:.back", row("check_auto"));
  await b.until(`document.querySelectorAll(".bottom tbody tr").length > 0`);
  await effect("overlaps_auto", () => switchTo("overlaps_auto", true), `/pairs|No items are in the same place/.test(document.querySelector(".bottom .actions").textContent)`, "true");
  seen.add("check_auto");
  await leave();
});

test("saving: the project file, the versions and the recovery copy", async () => {
  const path = join(dir, "Auto.frcdesign");
  b.answer(path);
  await b.press("css:[aria-label=Save]", ".top");
  await b.until(`!document.querySelector("h1 i")`);
  await page("Saving");
  await shot("s06-saving");
  await switchTo("save_project", true);
  await number("save_after_s", 5);
  await number("versions", 7);
  assert.equal(read(await settings(), "versions"), 7);
  await number("autosave_s", 1);
  await leave();
  await b.press("css:.leaf .name", ".left");
  await b.key("r", { code: "KeyR", modifiers: 8 });
  await b.until(`!!document.querySelector("h1 i")`);
  const at = Date.now();
  await b.until(`!document.querySelector("h1 i")`, 12000);
  assert.ok(Date.now() - at > 3500, "it waits for some seconds");
  assert.equal((await s.call("state")).dirty, false);
  assert.ok(existsSync(join(path, "project.json")));
  await page("Saving");
  await b.press("Standard values", ".page");
  await has("save_project", false);
  await b.key("Escape");
  // Without it the change stays unsaved, and the recovery copy keeps it
  await b.press("Undo", ".top");
  await wait(6500);
  assert.equal((await s.call("state")).dirty, true);
  b.answer(null);
  for (const id of ["save_project", "save_after_s", "versions", "autosave_s"]) seen.add(id);
});

test("exports: format, name and triangles", async () => {
  await page("Files and exports");
  await pick("exports.format", "stl");
  await b.fill("css:input", "{project} {date}", row("exports.name"));
  await leave();
  const size = async () => {
    const file = join(dir, `x${Math.random()}.stl`);
    b.answer(file);
    await b.press("Export", ".top");
    await b.until(`document.querySelector(".choices [aria-pressed=true] b").textContent === "STL"`);
    await b.js(`window.asked = []; window.prompt = ((old) => (t, d) => (window.asked.push(d), old(t, d)))(window.prompt)`);
    await b.press("Export", "dialog footer");
    for (let i = 0; i < 400 && !existsSync(file); i++) await wait(50);
    await b.until(`!document.querySelector("dialog")`);
    return readFileSync(file).length;
  };
  const fine = await size();
  const day = new Date();
  const date = [day.getFullYear(), day.getMonth() + 1, day.getDate()].map((n) => String(n).padStart(2, "0")).join("-");
  assert.equal((await b.js("window.asked"))[0], `/tmp/Two gears ${date}.stl`);
  await page("Files and exports");
  await switchTo("exports.fine", false);
  await leave();
  const simple = await size();
  assert.ok(simple < fine, `${simple} ${fine}`);
  await page("Files and exports");
  await b.press("Standard values", ".page");
  await has("exports.format", "step");
  for (const id of ["exports.format", "exports.name", "exports.fine"]) seen.add(id);
});

test("low power mode, the information page and its report", async () => {
  await page("General");
  await switchTo("low_power", true);
  await b.until("view.renderer.getPixelRatio() === 0.75 && !view.stage.sun.castShadow");
  await page("3D view");
  await b.until(`document.querySelector('${row("look.shadows")} fieldset').disabled`);
  await shot("s07-low-power");
  await page("This computer");
  await b.until(`document.querySelector(".report")`);
  await b.press("Copy a report", "dialog");
  const text = await b.js(`document.querySelector(".report").value`);
  assert.match(text, /Version: 0\.1\.0\nSystem: \w+, \w+, \d+ cores\nMemory: \d+ GB\nGraphics: .+\nPicture: \d+ × \d+/);
  assert.match(text, /Geometry processes: \d of at most 1/);
  assert.match(text, /Changed settings: .*low_power = true/);
  assert.ok(!text.includes("gears") && !text.includes(dir) && !text.includes("/"), text.slice(0, 400));
  await b.until(`document.querySelector(".toast, [role=status]")?.textContent.match(/copied|Copy/)`);
  await shot("s08-information");
  await page("General");
  await b.press("css:.back", row("low_power"));
  await b.until("view.renderer.getPixelRatio() === 2 && view.stage.sun.castShadow");
  // What the person had before is there again
  assert.equal(read(await settings(), "look.shadows"), true);
  seen.add("low_power");
});

test("search finds values, their choices, keys and pages", async () => {
  const field = "css:.settings nav input";
  const look = async (text) => { await b.fill(field, text, "body"); await b.until(`document.querySelector(".page.found")`); return b.js(`document.querySelector(".page.found").textContent`); };
  assert.match(await look("shadow"), /3D view.*Shadows/);
  await b.press("css:input", row("look.shadows"));
  await has("look.shadows", false);
  await b.press("css:.back", row("look.shadows"));
  await has("look.shadows", true);
  assert.match(await look("solidworks"), /Mouse and touchpad/);
  assert.match(await look("api key"), /Assistant.*API key/);
  await shot("s09-search");
  assert.match(await look("zzz"), /Nothing has this name/);
  assert.match(await look("tilt"), /Keys/);
  await b.press("Tilt 90°", ".page.found");
  await b.until(`document.querySelector(".keys")`);
  // A key finds its command too
  await b.fill("css:.page .search input", "R", "dialog");
  await b.until(`document.querySelector(".keys > div").textContent.startsWith("Rotate")`);
});

test("settings go to a file and come back, and all of them can be reset", async () => {
  await page("Privacy");
  await switchTo("remember", false);
  await switchTo("local_only", false);
  await b.press("Standard values", ".page");
  await has("remember", true);
  await has("local_only", true);
  for (const id of ["remember", "local_only"]) seen.add(id);
  await shot("s10-privacy");
  await page("General");
  await b.press("Purple", row("look.accent"));
  await has("look.accent", "purple");
  const file = join(dir, "settings.json");
  b.answer(file);
  await b.press("Export settings", ".page");
  for (let i = 0; i < 60 && !existsSync(file); i++) await wait(50);
  const written = JSON.parse(readFileSync(file));
  assert.equal(written.settings.look.accent, "purple");
  assert.ok(!("recent" in written.settings) && !("providers" in written.settings));
  b.answer("yes");
  await b.press("Reset all settings", ".page");
  await has("look.accent", "");
  await has("welcomed", true);
  b.answer(file);
  await b.press("Import settings", ".page");
  await has("look.accent", "purple");
  await b.until(`document.documentElement.dataset.accent === "purple"`);
  writeFileSync(file, "{}");
  await b.press("Import settings", ".page");
  await b.until(`document.body.textContent.includes("this is not a file with settings")`);
  b.answer("yes");
  await b.press("Reset all settings", ".page");
  await has("look.accent", "");
  b.answer(null);
  await leave();
});

test("projects: pictures, names, copies, order, search and the trash", async () => {
  for (const name of ["Alpha", "Beta"]) {
    await s.call("new", { name, season: null });
    await s.call("template", { template: { template: "gearbox", width_mm: 180, height_mm: 100, spacing_mm: 50, thickness_mm: 6 } });
    await s.call("save", { path: join(dir, name) });
  }
  await b.js("readAgain()");
  await b.until(`document.querySelector("h1").textContent.includes("Beta") && view.batches.length > 1`);
  await b.key("O", { code: "KeyO", modifiers: (process.platform === "darwin" ? 4 : 2) | 8 });
  const names = `[...document.querySelectorAll(".book")].map((e) => e.dataset.name).join()`;
  await b.until(`${names} === "Beta,Alpha,Two gears"`);
  // The open one has a picture now
  await b.until(`document.querySelector(".book[data-name=Beta] img")?.naturalWidth === 480`);
  await b.press("css:[aria-label='Rename Alpha']", ".home");
  await b.until(`document.activeElement.getAttribute("aria-label") === "New name"`);
  await b.send("Input.insertText", { text: "Gamma" });
  await b.key("Enter");
  await b.until(`${names} === "Beta,Gamma,Two gears"`);
  assert.ok(existsSync(join(dir, "Gamma.frcdesign")) && !existsSync(join(dir, "Alpha.frcdesign")));
  await b.press("css:[aria-label='Copy Beta']", ".home");
  await b.until(`${names} === "Beta,Beta copy,Gamma,Two gears"`);
  await b.choose(".home [aria-label=Order]", "name");
  await b.until(`${names} === "Beta,Beta copy,Gamma,Two gears"`);
  await b.fill("css:[aria-label='Search for a project']", "gam", ".home");
  await b.until(`${names} === "Gamma"`);
  await b.press("css:[aria-label='Put Gamma in the trash']", ".home");
  await b.until(`${names} === ""`);
  assert.ok(!existsSync(join(dir, "Gamma.frcdesign")));
  await b.fill("css:[aria-label='Search for a project']", "", ".home");
  await shot("s11-projects");
  await b.press("Trash (1)", ".home");
  await shot("s12-trash");
  await b.press("Put back", ".home");
  await b.until(`document.querySelector(".home").textContent.includes("The trash is empty")`);
  assert.ok(existsSync(join(dir, "Gamma.frcdesign", "project.json")));
  await b.press("Projects", ".home header");
  await b.press("css:[aria-label='Open Gamma']", ".home");
  await b.until(`document.querySelector("h1").textContent.includes("Gamma")`);
  await b.key("O", { code: "KeyO", modifiers: (process.platform === "darwin" ? 4 : 2) | 8 });
  await b.press("css:[aria-label='Put Beta copy in the trash']", ".home");
  await b.press("Trash (1)", ".home");
  b.answer("yes");
  await b.press("Delete for ever", ".home");
  await b.until(`document.querySelector(".home").textContent.includes("The trash is empty")`);
  b.answer(null);
  assert.ok(!existsSync(join(dir, "Beta copy.frcdesign")));
  await b.press("Back to the robot", ".home");
});

test("the start: a new project, the last one, or the menu", async () => {
  await page("General");
  await pick("start", "last");
  await leave();
  seen.add("start");
  const { data } = s;
  s.stop();
  await wait(300);
  const again = async (check) => {
    const other = await server(data);
    const window = await browser(other.url);
    try {
      await window.until("document.documentElement.dataset.ready !== undefined");
      await window.until(check);
      assert.deepEqual(window.problems, []);
    } finally {
      await window.close();
      other.stop();
      await wait(300);
    }
  };
  await again(`document.querySelector("h1").textContent.includes("Gamma")`);
  const file = join(data, "settings.json");
  writeFileSync(file, JSON.stringify({ ...JSON.parse(readFileSync(file)), start: "" }));
  await again(`document.querySelectorAll(".home .book").length === 3`);
  writeFileSync(file, JSON.stringify({ ...JSON.parse(readFileSync(file)), start: "new" }));
  await again(`!document.querySelector(".home") && document.querySelector("h1").textContent.includes("Robot")`);
});

test("no option is without a test of its effect", async () => {
  const text = readFileSync(join(import.meta.dirname, "../../app/ui/src/options.tsx"), "utf8");
  const ids = [...text.matchAll(/(?:\{ id: |check\(|speed\()"([\w.]+)"/g)].map((m) => m[1]);
  assert.ok(ids.length > 40, `${ids.length}`);
  assert.deepEqual(ids.filter((id) => !seen.has(id)), []);
});
