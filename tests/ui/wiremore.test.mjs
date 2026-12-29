/** Slack, chosen parts, reasons and holes for cables in the window like a person. Run: node --test tests/ui/wiremore.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b;
const doc = async () => (await s.call("state")).document;
const run = async (command) => (await s.call("run", { command })).touched;
const shot = async (name) => shots && (await wait(500), await b.shot(join(shots, `${name}.png`)));
async function becomes(check, what) {
  for (let i = 0; i < 200; i++) {
    const d = await doc();
    if (check(d)) return d;
    await wait(50);
  }
  throw new Error(`the project does not get: ${what}`);
}
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`document.querySelector(".toast")?.textContent ?? "no message"`)}`;
    if (shots) await b.shot(join(shots, `FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});
const length = (name) => b.js(`(() => { const r = [...document.querySelectorAll("tr[data-wire]")].find((r) => r.querySelector("input").value === ${JSON.stringify(name)}); return +r?.querySelector('[aria-label="Length"]').value; })()`);
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined && view.data.leaves.length > 0"));
const checks = () => b.js(`document.querySelector(".bottom table")?.textContent`);
let post;

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en" } });
  await s.call("new", { name: "Wires" });
  const { root } = await doc();
  const block = async (name, size, at) => {
    const [id] = await run({ do: "put_part", part: { name, material: "aluminium_6061", features: [{ name: "Body", type: "box", size }] } });
    return (await run({ do: "put_instance", assembly: root, instance: { name, source: { type: "part", id }, transform: { at, rotation: [0, 0, 0, 1] } } }))[0];
  };
  await block("Base", [600, 500, 5], [-300, -250, 0]);
  await block("Wall", [6, 300, 150], [-3, -250, 5]);
  post = await block("Post", [40, 40, 60], [-20, 150, 5]);
  const [left, right] = [await block("Left box", [40, 40, 30], [-240, -120, 5]), await block("Right box", [40, 40, 30], [200, -120, 5])];
  for (const n of [1, 2, 3]) await run({ do: "put_wire", wire: { name: `W${n}`, from: { instance: left }, to: { instance: right }, awg: 12, breaker_a: 40 } });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined && view.data.leaves.length > 0");
  await b.press("Wiring", ".bottom");
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("a chosen wire has its own slack and goes along a chosen part", async () => {
  await b.until(`document.querySelector('tr[data-wire] [aria-label="Length"]')?.value > 100`);
  const id = (await doc()).wires[0].id;
  await b.press("css:.swatch", `tr[data-wire="${id}"]`);
  await b.until(`document.querySelector("tr.more")`);
  const first = await length("W1");
  await b.fill("css:[aria-label=Slack]", "40", "tr.more");
  await becomes((d) => d.wires[0].slack_percent === 40, "the slack");
  for (let i = 0; i < 100 && !((await length("W1")) > first + 100); i++) await wait(50);
  assert.ok((await length("W1")) > first + 100);
  await b.choose(`tr.more [aria-label="Add a part"]`, post);
  await becomes((d) => d.wires[0].via?.[0].instance === post, "the part on the way");
  await b.until(`document.querySelector("tr.more .via")?.textContent.includes("Post")`);
  await b.until(`view.wires.lines.find((l) => l.wire === "${id}")?.points.some((p) => p.y > 100)`);
  await b.js("view.fit([-0.6, -1, 1])");
  await shot("80-wire-more");
  await b.press("Do not go along Post", "tr.more");
  await becomes((d) => !d.wires[0].via?.length, "the short way");
  await b.press("Undo", ".top");
  await becomes((d) => d.wires[0].via?.length === 1, "the part again");
  await b.press("Undo", ".top");
  await b.press("Undo", ".top");
  await becomes((d) => d.wires[0].slack_percent === undefined, "the usual slack");
});

test("holes for cables are found, cut as one step, and taken back", async () => {
  await b.until(`document.querySelector('tr[data-wire] [aria-label="Length"]')?.value > 100`);
  const long = await length("W2");
  await b.press("Holes for cables", ".bottom");
  await b.fill("css:[aria-label='Wall of the grommet']", "2", "dialog");
  await b.press("Find places", "dialog footer");
  const text = await b.until(`document.querySelector("dialog table")?.textContent`);
  assert.match(text, /Wall.*Ø 1\d(\.\d)? mm.*3/);
  await shot("81-cable-holes");
  await b.press("Cut the hole", "dialog footer");
  const d = await becomes((d) => d.parts.find((p) => p.name === "Wall").features.length === 2, "the hole");
  assert.match(d.parts.find((p) => p.name === "Wall").features[1].name, /Cable hole .* mm, grommet .* mm inside/);
  await b.until("view.wires.about.rings === 1");
  for (let i = 0; i < 100 && !((await length("W2")) < long - 100); i++) await wait(50);
  assert.ok((await length("W2")) < long - 100);
  await b.js("view.fit([-1, -0.5, 0.7])");
  await shot("82-cable-hole-cut");
  await b.press("Holes for cables", ".bottom");
  await b.press("Find places", "dialog footer");
  await b.until(`document.querySelector("dialog")?.textContent.includes("No hole would help.")`);
  await b.js(`document.querySelector("dialog").dispatchEvent(new Event("cancel", { cancelable: true }))`);
  await b.until(`!document.querySelector("dialog")`);
  await b.press("Undo", ".top");
  await becomes((d) => d.parts.find((p) => p.name === "Wall").features.length === 1, "no hole after undo");
});

test("a wire without a way says why", async () => {
  const d = await doc();
  const [part] = await run({ do: "put_part", part: { name: "Turret", material: "aluminium_6061", features: [{ name: "Body", type: "box", size: [100, 100, 20] }] } });
  const [turret] = await run({ do: "put_instance", assembly: d.root, instance: { name: "Turret", source: { type: "part", id: part }, transform: { at: [-50, 120, 75], rotation: [0, 0, 0, 1] } } });
  await run({ do: "put_joint", assembly: d.root, joint: { name: "Turntable", kind: "revolute", parent: post, child: turret, origin: [0, 170, 70], axis: [0, 0, 1] } });
  const [id] = await run({ do: "put_wire", wire: { name: "To turret", from: d.wires[0].from, to: { instance: turret }, awg: 12, breaker_a: 40 } });
  await reload();
  await b.press("Wiring", ".bottom");
  await b.until(`document.querySelector('tr[data-wire="${id}"]')`);
  await b.press("css:.swatch", `tr[data-wire="${id}"]`);
  assert.match(await b.until(`document.querySelector("tr.more .warn")?.textContent`), /over the joint Turntable, which turns without an end/);
  await shot("83-wire-lost");
  await b.press("css:.tabs button", ".bottom");
  await b.until(`document.querySelector(".bottom table")?.textContent.includes("winds it up To turret")`);
  assert.doesNotMatch(await checks(), /No free way for a wire/);
});

test("the checks of an FTC robot, and everything in Turkish", async () => {
  await s.call("new", { name: "FTC" });
  await s.call("make", { id: "robot_ftc", fields: {} });
  const d = await doc();
  const at = (key) => d.assemblies.flatMap((a) => a.instances).find((i) => i.source.key === key).id;
  await run({ do: "put_instance", assembly: d.root, instance: { name: "Power switch", source: { type: "component", key: "bussmann-cb285-120" }, transform: { at: [0, 0, 400], rotation: [0, 0, 0, 1] } } });
  await run({ do: "put_wire", wire: { name: "Thin", from: { instance: at("rev-slim-battery") }, to: { instance: at("rev-control-hub") }, awg: 22, breaker_a: 20 } });
  await reload();
  await b.press("css:.tabs button", ".bottom");
  await b.until(`document.querySelector(".bottom table")?.textContent.includes("go around the main power switch")`);
  const text = await checks();
  assert.match(text, /go around the main power switch.*Thin/);
  assert.match(text, /18 AWG or thicker for the battery and motors.*Thin/);
  await b.js("view.fit([-0.8, -1, 0.9])");
  await shot("84-ftc-wires");
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, language: "tr", theme: "dark" } });
  await reload();
  await b.press("css:.tabs button", ".bottom");
  await b.until(`document.querySelector(".bottom table")?.textContent.includes("ana güç şalterini atlıyor")`);
  await shot("85-ftc-checks-turkish");
  await b.press("Kablolama", ".bottom");
  await b.press("css:.swatch", "tr[data-wire]");
  await b.until(`document.querySelector("tr.more")`);
  await b.press("Kablo delikleri", ".bottom");
  await b.press("Yer bul", "dialog footer");
  await b.until(`document.querySelector("dialog table, dialog p + div + p")`);
  await shot("86-holes-turkish");
  assert.deepEqual(await b.js("[...missing]"), []);
  assert.deepEqual(b.problems, []);
});
