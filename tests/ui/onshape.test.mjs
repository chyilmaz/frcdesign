/** Menu → Onshape, with a stand-in for its server. Run: node --test tests/ui/onshape.test.mjs */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, temporary, wait } from "./browser.mjs";
import { ID, onshape } from "./onshape.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = temporary("frc-onshape-");
const robot = { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } };
let s, b, o;
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `t-${name}.png`)));
const field = (name, value) => b.fill(`css:[aria-label="${name}"]`, value, "dialog");
const says = (text) => b.until(`document.querySelector("dialog")?.textContent.includes(${JSON.stringify(text)})`);
const items = async () => (await s.call("scene")).leaves.length;
const idle = async () => {
  for (;;) {
    const x = await s.call("onshape");
    if (!x.job.phase) return x.job;
    await wait(50);
  }
};
const link = `https://cad.onshape.com/documents/${ID.document}/w/${ID.space}/e/${ID.assembly}?renderMode=0`;
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    if (shots) await b.shot(join(shots, `t-FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});

before(async () => {
  o = await onshape();
  s = await server(undefined, { FRC_ONSHAPE: o.url });
  await s.call("settings").then((x) => s.call("set_settings", { settings: { ...x.settings, welcomed: true } }));
  // What Onshape has: a chassis as an assembly, and one plate
  await s.call("template", robot);
  const { document } = await s.call("state");
  const whole = join(out, "whole.step"), plate = join(out, "plate.step");
  await s.call("export", { format: "step", path: whole });
  await s.call("export", { format: "step", part: document.parts[0].id, path: plate });
  Object.assign(o.files, { [ID.assembly]: readFileSync(whole), [ID.parts]: readFileSync(plate) });
  o.count = await items();
  o.plate = document.parts[0].name;
  await s.call("new", { name: "Mine" });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  await b?.close();
  s?.stop();
  o?.stop();
});

test("the key is entered one time", async () => {
  await b.press("Menu", ".top");
  await b.press("Onshape", ".popup");
  await says("Onshape needs a key");
  await shot("90-onshape-key");
  await field("Access key", "access");
  await field("Secret key", "wrong");
  await b.press("Save key", "dialog");
  await field("Link of the document", link);
  await b.press("Look", "dialog");
  await b.until(`document.body.textContent.includes("Onshape does not accept the API key")`);
  await b.press("Change key", "dialog");
  await field("Access key", "access");
  await field("Secret key", "secret");
  await b.press("Save key", "dialog");
  await b.until(`!!document.querySelector("[placeholder^=https]")`);
  await assert.rejects(s.call("onshape_key", { host: "onshape.com.evil.org", access: "a", secret: "b" }), /like cad.onshape.com/);
  assert.ok(!JSON.stringify([await s.call("onshape"), await s.call("log")]).includes("secret:") && !JSON.stringify(await s.call("log")).includes("wrong"));
});

test("an assembly comes with its items, and one undo removes it", async () => {
  await field("Link of the document", link);
  await b.press("Look", "dialog");
  await says("Team robot");
  assert.equal(await b.js(`document.querySelector("dialog [aria-selected=true]").textContent`), "RobotAssembly");
  assert.equal(await b.js(`document.querySelectorAll("dialog [role=option]").length`), 2);
  await shot("91-onshape-tabs");
  await b.press("Add to the robot", "dialog");
  await b.until(`!document.querySelector("dialog")`, 60000);
  assert.equal(await items(), o.count);
  assert.deepEqual(o.elsewhere, [null], "the key goes only to Onshape");
  await shot("92-onshape-robot");
  await s.call("undo");
  assert.equal(await items(), 0);
});

test("a part has its number and its mass", async () => {
  o.about = [{ name: "Plates", partNumber: "T-001", material: { displayName: "6061", properties: [{ name: "DENS", value: "2700", units: "kg/m^3" }] } }];
  o.limit = 429;
  const found = await s.call("onshape_open", { link: link.replace(ID.assembly, ID.parts) });
  assert.deepEqual([found.chosen, o.limit], [ID.parts, 0], "it waits and asks again");
  await s.call("onshape_import", { place: found.place, tab: ID.parts, kind: "parts", name: "Plates" });
  assert.equal((await idle()).error, null);
  const [part] = (await s.call("state")).document.parts;
  assert.equal(part.part_number, "T-001");
  assert.ok(part.mass_kg > 0.05 && part.mass_kg < 20, part.mass_kg);
  await s.call("undo");
});

test("a failure, a limit and a stop change nothing", async () => {
  const start = () => s.call("onshape_import", { place: `d/${ID.document}/w/${ID.space}`, tab: ID.assembly, kind: "assembly", name: "R" });
  o.state = "FAILED";
  await start();
  assert.match((await idle()).error, /could not translate it: Export failed/);
  o.state = "ACTIVE";
  await start();
  await assert.rejects(start(), /busy/);
  await s.call("onshape_stop");
  assert.equal((await idle()).error, null);
  o.state = "DONE";
  o.limit = 402;
  await start();
  assert.match((await idle()).error, /yearly number/);
  o.limit = 0;
  // Another project is open when the parts arrive
  await start();
  await s.call("new", { name: "Other" });
  assert.match((await idle()).error ?? "", /another project/);
  await assert.rejects(s.call("onshape_open", { link: link.replace("cad.", "team.") }), /the API key is for/);
  await assert.rejects(s.call("onshape_open", { link: "https://example.org/x" }), /not a link/);
  assert.equal(await items(), 0);
});

test("the robot goes to a new document", async () => {
  await s.call("template", robot);
  await b.js("readAgain()");
  await b.press("Menu", ".top");
  await b.press("Onshape", ".popup");
  await b.press("To Onshape", "dialog");
  await shot("93-onshape-send");
  await b.press("Send to Onshape", "dialog");
  await says("Free accounts can only create public documents");
  await b.press("Public document", "dialog");
  await says("Everyone can see and copy it.");
  await b.press("Send to Onshape", "dialog");
  await says("The robot is in Onshape.");
  await shot("94-onshape-sent");
  assert.equal(await b.js(`document.querySelector("dialog .ok a").href`), `https://cad.onshape.com/documents/${ID.document}/w/${ID.space}/e/${ID.made}`);
  assert.ok(o.sent.file.startsWith("ISO-10303-21") && o.sent.file.trimEnd().endsWith("END-ISO-10303-21;"));
  assert.deepEqual([o.sent.translate, o.sent.flattenAssemblies, o.sent.formatName], ["true", "false", ""]);
  await b.press("Forget key", "dialog");
  await says("Onshape needs a key");
  assert.equal((await s.call("onshape")).host, null);
});
