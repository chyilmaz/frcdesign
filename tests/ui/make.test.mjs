/** Makers, templates, the wizard and the calculators in the window. Run: node --test tests/ui/make.test.mjs */
import assert from "node:assert/strict";
import { existsSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { deflateSync } from "node:zlib";
import { browser, temporary, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = temporary("frc-out-");
let s, b;
const shot = async (name) => shots && (await wait(450), await b.shot(join(shots, `${name}.png`)));
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`document.querySelector(".toast")?.textContent ?? "no message"`)}`;
    if (shots) await b.shot(join(shots, `FAIL-make-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});
const document_ = async () => (await s.call("state")).document;
async function becomes(check, what) {
  for (let i = 0; i < 400; i++, await wait(50)) {
    const d = await document_();
    if (check(d)) return d;
  }
  throw new Error(`the project does not get: ${what}`);
}
const settings = async (more) => s.call("set_settings", { settings: { ...(await s.call("settings")).settings, ...more } });
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined"));
const closed = () => b.until(`!document.querySelector("dialog")`);
/** The preview shows the numbers of the form: the weight comes last */
const ready = () => b.until(`document.querySelector("dialog dd[data-mass]") && makeView.data.leaves.length > 0 && !document.querySelector(".stage[aria-busy=true]")`, 60000);
const field = (name) => `css:dialog [aria-label="${name}"]`;
const result = (name) => b.until(`(() => { const d = [...document.querySelectorAll("dialog .results dt")].find((x) => x.textContent === ${JSON.stringify(name)}); return d && d.nextElementSibling.textContent; })()`);
const top = (d) => d.assemblies.find((a) => a.id === d.root);
const pick = (key, value) => b.choose(`dialog [data-field="${key}"] select`, value);

before(async () => {
  s = await server();
  await settings({ welcomed: true, language: "en" });
  await s.call("new", { name: "Makers", season: 2026 });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("a gear is made, a wrong number is explained, and the numbers can be changed later", async () => {
  await b.press("Make", ".top");
  await b.fill("css:dialog .search input", "sprocket");
  await b.until(`document.querySelectorAll("dialog .kinds button").length === 2`);
  await b.fill("css:dialog .search input", "");
  await b.press("Gear", "dialog .kinds");
  await ready();
  await b.fill(field("Number of teeth"), "500");
  await b.until(`document.querySelector('dialog [data-field="teeth"].wrong .err')?.textContent === "Number of teeth: it must be from 8 to 300"`);
  assert.equal(await b.js(`document.querySelector("dialog footer .main").disabled`), true);
  await shot("make-1-wrong");
  await b.fill(field("Number of teeth"), "24*2");
  await ready();
  // Fields of a shape that is not chosen are not shown
  assert.equal(await b.js(`!!document.querySelector('dialog [data-field="bore_mm"]')`), false);
  await pick("bore", "round");
  await b.until(`document.querySelector('dialog [data-field="bore_mm"]')`);
  await b.fill(field("Hole diameter"), "8");
  await ready();
  await shot("make-2-gear");
  await b.press("Add to robot", "dialog");
  await closed();
  const d = await becomes((d) => d.parts.length === 1, "a gear");
  const gear = d.parts[0].features[0];
  assert.deepEqual([gear.type, gear.teeth, gear.bore], ["gear", 48, { shape: "round", diameter: 8 }]);

  await b.press("Change the numbers", ".right");
  await b.until(`document.querySelector('dialog [aria-label="Number of teeth"]')?.value === "48"`);
  await b.fill(field("Number of teeth"), "30");
  await ready();
  await b.press("Change", "dialog footer");
  await closed();
  const e = await becomes((d) => d.parts[0].features[0].teeth === 30, "30 teeth");
  assert.deepEqual([e.parts.length, e.parts[0].id, top(e).instances.length], [1, d.parts[0].id, 1]);
  await b.press("Undo", ".top");
  await becomes((d) => d.parts[0].features[0].teeth === 48, "the old gear");
});

test("the next part stands beside the robot", async () => {
  await b.press("Make", ".top");
  await b.press("Plate with a hole circle", "dialog .kinds");
  await ready();
  await b.press("Add to robot", "dialog");
  await closed();
  await becomes((d) => d.parts.length === 2, "a plate");
  assert.equal((await s.call("overlaps")).pairs.length, 0);
});

test("a template has a preview with joints, and comes with its mechanism", async () => {
  await b.press("Template", ".top");
  await b.press("Elevator, cascade", "dialog .kinds");
  await ready();
  const high = () => b.js("makeView.bounds().max.z");
  const low = await high();
  await b.js(`(() => { const e = document.querySelector('dialog input[type=range]'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, "1"); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await b.until(`makeView.bounds().max.z > ${low + 200}`);
  await shot("make-3-template");
  await b.press("Add to robot", "dialog");
  await closed();
  const d = await becomes((d) => d.mechanisms.some((m) => m.type === "elevator"), "an elevator");
  assert.ok(d.assemblies.flatMap((a) => a.joints).some((j) => j.follows));
  const made = d.assemblies.find((a) => a.make?.id === "elevator_cascade");
  await b.press("Change the numbers", ".right");
  await b.until(`document.querySelector("dialog h2").textContent === "Change Elevator, cascade"`);
  await b.key("Escape");
  await closed();
  assert.ok(made);
});

test("the wizard builds a robot with electronics", async () => {
  await s.call("new", { name: "Wizard", season: 2026 });
  await reload();
  await b.press("Robot wizard", ".left");
  await b.press("css:.examples button:nth-of-type(1)", "dialog");
  await b.until(`document.querySelector("dialog .examples button").getAttribute("aria-pressed") === "true"`);
  await ready();
  await shot("make-4-wizard");
  await b.press("Next", "dialog footer");
  await b.fill(field("Length of the frame"), "300");
  await b.until(`document.querySelector('dialog [data-field="length"].wrong')`);
  await b.press("Motors", "dialog .kinds");
  // The error is also shown in another step
  await b.until(`document.querySelector("dialog [role=alert]")?.textContent.startsWith("Length of the frame")`);
  await b.press("Size and drive base", "dialog .kinds");
  await b.fill(field("Length of the frame"), "700");
  await b.press("Next", "dialog footer");
  await b.until(`document.querySelector('dialog [data-field="main"]')`);
  await b.press("Electronics", "dialog .kinds");
  await b.until(`document.querySelector('dialog [data-field="control"] select')?.value === "ni-roborio-2"`);
  await b.press("Next", "dialog footer");
  await b.until(`document.querySelectorAll("dialog .parts-list tbody tr").length > 30`, 60000);
  await ready();
  await shot("make-5-parts-list");
  await b.press("Build the robot", "dialog footer");
  await closed();
  const d = await becomes((d) => d.wires.length > 10, "wires");
  assert.ok(d.mechanisms.some((m) => m.type === "drivetrain"));
  const robot = d.assemblies.find((a) => a.make?.id === "robot_frc");
  assert.equal(robot.make.values.length, 700);
  assert.equal(top(d).instances.length, 1);
  const { overlaps, analysis } = { overlaps: await s.call("overlaps"), analysis: await s.call("analysis") };
  assert.deepEqual(overlaps.pairs, []);
  assert.deepEqual(analysis.findings.filter((f) => f.level === "error"), []);
  await b.js("view.fit([-1,-1.3,0.9])");
  await shot("make-6-robot");
});

test("an FTC robot is chosen from its example", async () => {
  await b.press("css:.left .leaf .name", "body").catch(() => {});
  await b.press("Commands", ".top");
  await b.fill("css:dialog input", "Robot wizard");
  await b.key("Enter").catch(() => {});
  await b.js(`document.querySelector("dialog .palette button")?.click()`);
  await b.press("css:.examples:nth-of-type(2) button:nth-of-type(3)", "dialog");
  await ready();
  await b.press("Size and drive base", "dialog .kinds");
  await b.until(`document.querySelector('dialog [data-field="base"] select')?.value === "tank"`);
  await shot("make-7-ftc");
  await b.key("Escape");
  await closed();
});

test("a calculator gives numbers at once", async () => {
  await b.press("Menu", ".top");
  await b.press("Calculators", ".popup");
  await b.press("Distance for two gears", "dialog .kinds");
  await b.fill(field("Teeth of the second gear"), "60");
  await b.fill(field("Extra distance of the shafts"), "0");
  await b.until(`[...document.querySelectorAll("dialog .results dd")].some((x) => x.textContent === "46.99 mm")`);
  await b.press("Unit converter", "dialog .kinds");
  await b.until(`[...document.querySelectorAll("dialog .results dd")].some((x) => x.textContent === "25.4 mm")`);
  await b.press("Pneumatics", "dialog .kinds");
  await b.fill(field("Diameter of the rod"), "45");
  await b.until(`document.querySelector('dialog [data-field="rod"].wrong .err')?.textContent.includes("thinner than the bore")`);
  await b.fill(field("Diameter of the rod"), "11.1");
  await result("Force out, each");
  await shot("make-8-calculator");
  await b.key("Escape");
  await closed();
});

/** A grey picture: left half black, right half white */
function png(w, h) {
  const crc = (d) => { let c = ~0; for (const x of d) { c ^= x; for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1)); } return ~c >>> 0; };
  const chunk = (type, data) => { const body = Buffer.concat([Buffer.from(type), data]); const [a, z] = [Buffer.alloc(4), Buffer.alloc(4)]; a.writeUInt32BE(data.length); z.writeUInt32BE(crc(body)); return Buffer.concat([a, body, z]); };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head[8] = 8;
  const rows = Buffer.concat(Array.from({ length: h }, () => Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, (_, x) => (x < w / 2 ? 0 : 255)))])));
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", head), chunk("IDAT", deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}

test("a picture becomes an STL file", async () => {
  await b.press("Make", ".top");
  await b.press("Relief from a picture", "dialog .kinds");
  const picture = join(out, "half.png"), file = join(out, "half.stl");
  writeFileSync(picture, png(40, 20));
  const { result: { objectId } } = await b.send("Runtime.evaluate", { expression: `document.querySelector("dialog input[type=file]")` });
  await b.send("DOM.setFileInputFiles", { files: [picture], objectId });
  await b.until(`document.querySelector("dialog canvas")?.width === 40`);
  await shot("make-9-relief");
  b.answer(file);
  await b.press("Write an STL file", "dialog footer");
  await closed();
  b.answer(null);
  assert.ok(existsSync(file));
  assert.equal((statSync(file).size - 84) % 50, 0);
  assert.ok(statSync(file).size > 84 + 50 * 2 * 39 * 19);
});

test("everything is also there in Turkish", async () => {
  await settings({ language: "tr" });
  await reload();
  for (const [kind, id] of [["Yap", null], ["Şablon", null]]) {
    await b.press(kind, ".top");
    const names = await b.until(`document.querySelectorAll("dialog .kinds .scroll button").length > 5 && [...document.querySelectorAll("dialog .kinds .scroll button")].map((x) => x.textContent)`);
    for (let i = 0; i < names.length; i++) {
      await b.js(`document.querySelectorAll("dialog .kinds .scroll button")[${i}].click()`);
      await b.until(`document.querySelector("dialog h3")?.textContent === ${JSON.stringify(names[i])}`);
    }
    await ready().catch(() => id);
    await shot(`make-tr-${kind}`);
    await b.key("Escape");
    await closed();
  }
  assert.deepEqual(await b.js("[...missing]"), []);
  await settings({ language: "en" });
});
