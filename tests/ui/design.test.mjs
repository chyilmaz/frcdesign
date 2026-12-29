/** The design screen as a new person sees it: few buttons, columns that close, one tool at a time, and the menu of the right button */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

let s, b;
const shots = process.env.SHOTS;
const shot = async (name) => shots && (await wait(450), await b.shot(join(shots, `${name}.png`)));
const root = async () => { const { document: d } = await s.call("state"); return d.assemblies.find((a) => a.id === d.root); };
const width = (part) => b.js(`document.querySelector("${part}")?.getBoundingClientRect().width ?? 0`);
/** What reaches over the edge of the right column; text that ends with … is meant so */
const wide = () => b.js(`(() => { const r = document.querySelector(".right").getBoundingClientRect(); return [...document.querySelectorAll(".right *")].filter((e) => e.getClientRects().length && !e.closest("svg, .cut") && e.getBoundingClientRect().right > r.right + 1).map((e) => e.className || e.tagName); })()`);
const menu = () => b.until(`document.querySelector(".context") && [...document.querySelectorAll(".context button span")].map((x) => x.textContent)`);

before(async () => {
  s = await server();
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en", full: false } });
  await s.call("new", { name: "Design", season: 2026 });
  await s.call("place_component", { key: "rev-neo-v1-1", at: { at: [0, 0, 100], rotation: [0, 0, 0, 1] } }).catch(() => s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i" } }));
  b = await browser(s.url, { table: false });
  await b.until("document.documentElement.dataset.ready !== undefined && view.batches.length > 0");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("the opening goes away and leaves nothing over the window", () => b.until(`!document.querySelector("#opening")`, 4000));

test("the columns close one by one and stay closed after a new start", async () => {
  assert.ok((await width(".left")) > 150 && (await width(".right")) > 150);
  const middle = await width(".center");
  await b.press("Close the left side", "body");
  await b.until(`document.querySelector(".center").getBoundingClientRect().width > ${middle + 100}`);
  assert.ok((await width(".right")) > 150);
  await b.press("Close the right side", "body");
  await b.until(`document.querySelector(".center").getBoundingClientRect().width === innerWidth`);
  await shot("90-closed");
  await b.js("location.reload()");
  await wait(300);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.until(`document.querySelector(".center").getBoundingClientRect().width === innerWidth`);
  await b.press("Open the left side", "body");
  await b.press("Open the right side", "body");
  await b.until(`document.querySelector(".left").getBoundingClientRect().width > 150 && document.querySelector(".right").getBoundingClientRect().width > 150`);
});

test("one tool is open at a time, and nothing is wider than its column", async () => {
  for (const name of ["Plate", "Make lighter", "Wires", "Check"]) {
    await b.press(name, ".ribbon");
    await b.until(`document.querySelectorAll(".ribbon > button[aria-pressed=true]").length === 1 && document.querySelector(".ribbon > button[aria-pressed=true]").textContent.startsWith("${name}")`);
    await wait(250);
    assert.deepEqual(await wide(), [], name);
    await shot(`91-${name.replace(" ", "-")}`);
  }
  await b.press("Check", ".ribbon");
  await b.until(`!document.querySelector(".ribbon > button[aria-pressed=true]")`);
});

test("the values of a selected item fit in the column", async () => {
  await b.press("Parts", "body").catch(() => b.press("css:.left .tabs button:nth-child(2)", "body"));
  await b.press("css:.leaf .name", ".left");
  await b.until(`!!document.querySelector(".right .acts-row")`);
  await b.js(`document.querySelectorAll(".right details").forEach((d) => (d.open = true))`);
  await wait(250);
  assert.deepEqual(await wide(), []);
  await shot("91-item");
});

test("the right button opens a menu for an item and for an empty place", async () => {
  await b.until("view.batches.length > 0");
  await b.js("view.fit([-1, -1.3, 0.9])");
  await wait(400);
  const [on, off] = await b.js(`(() => {
    const r = view.renderer.domElement.getBoundingClientRect(); let on, off;
    for (let y = r.y + 30; y < r.bottom - 30; y += 9) for (let x = r.x + 40; x < r.right - 160; x += 9) view.pick(x, y) ? (on ??= view.pick(x + 3, y + 3) && [x + 3, y + 3]) : (off ??= [x, y]);
    return [on, off];
  })()`);
  const right = (at) => b.click(...at, { button: "right" });
  await right(on);
  const item = await menu();
  assert.ok(["Copy", "Hide", "Show only this"].every((x) => item.includes(x)), String(item));
  await shot("92-menu");
  const count = (await root()).instances.filter((i) => !i.hidden).length;
  await b.press("Hide", ".context");
  for (let i = 0; i < 80 && (await root()).instances.filter((x) => !x.hidden).length === count; i++) await wait(50);
  assert.equal((await root()).instances.filter((i) => !i.hidden).length, count - 1);
  assert.equal(await b.js(`!!document.querySelector(".context")`), false);
  await b.until("view.batches.length > 0");
  await right(off);
  assert.ok((await menu()).includes("Add a part"));
  await b.key("Escape");
  await b.until(`!document.querySelector(".context")`);
  assert.equal(await b.js(`dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })) || document.body.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }))`), false, "the menu of the browser stays away");
});
