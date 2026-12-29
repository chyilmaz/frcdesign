/** Exercises, rules of the team and the simple window. Run: node --test tests/ui/learn.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b;
const shot = async (name) => shots && (await wait(450), await b.shot(join(shots, `${name}.png`)));
const settings = async () => (await s.call("settings")).settings;
const menu = async (name) => (await b.press("Menu"), await b.press(name, ".popup"));

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await settings()), welcomed: true, language: "en" } });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("an exercise shows its goals and is solved in the window", async () => {
  await menu("Exercises");
  await b.until(`document.querySelectorAll(".exercises button").length === 8`);
  await shot("70-exercises");
  await b.js(`[...document.querySelectorAll(".exercises button")].find((x) => x.textContent.includes("Two devices")).click()`);
  await b.until(`document.querySelectorAll(".goals li").length === 2 && document.querySelectorAll(".goals .ok").length === 1`);
  await b.press("Help", ".lesson");
  await shot("71-exercise");
  // As the help says: the failed line selects the device
  await b.until(`[...document.querySelectorAll(".bottom tr.link")].some((x) => x.textContent.includes("CAN ID used twice"))`);
  await b.js(`[...document.querySelectorAll(".bottom tr.link")].find((x) => x.textContent.includes("CAN ID used twice")).click()`);
  await b.until(`[...document.querySelectorAll(".right .row")].some((x) => x.textContent.startsWith("CAN ID"))`);
  await b.js(`(() => { const i = [...document.querySelectorAll(".right .row")].find((x) => x.textContent.startsWith("CAN ID")).querySelector("input"); i.focus(); i.select(); })()`);
  await b.key("3", { code: "Digit3" });
  await b.key("Enter", { code: "Enter" });
  await b.until(`document.querySelector(".lesson")?.textContent.includes("Repaired!")`);
  await shot("72-repaired");
  await b.press("Next exercise", ".lesson");
  await b.until(`document.querySelectorAll(".exercises .done").length === 1`);
  await b.press("Close", "dialog");
});

test("a rule of the team is added in the settings and checked", async () => {
  await s.call("new", { name: "Rules", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i" } });
  await b.js("readAgain()");
  await b.press("Settings", ".top");
  await b.press("Team rules", "dialog nav");
  await b.press("Add a rule", "dialog");
  await b.until(`document.querySelectorAll(".rule").length === 1`);
  await b.fill("css:.rule [aria-label='At most']", "5", "dialog");
  await b.press("css:.rule .check", "dialog");
  await shot("73-rules");
  const rule = (await settings()).rules[0];
  assert.deepEqual([rule.measure, rule.most, rule.must], ["weight", 5, true]);
  await b.press("Close", "dialog");
  await b.until(`[...document.querySelectorAll(".bottom tr")].some((x) => x.textContent.startsWith("Fails") && x.textContent.includes("Weight reserve"))`);
});

test("the simple window has fewer buttons with names", async () => {
  const tabs = () => b.js(`document.querySelectorAll(".bottom .tabs button").length`);
  const all = await tabs();
  await b.press("Settings", ".top");
  await b.press("General", "dialog nav");
  await b.press("Simple window: fewer buttons, and their names are shown", "dialog");
  await b.until(`!!document.querySelector(".tools.named")`);
  await b.press("Close", "dialog");
  assert.ok((await tabs()) < all);
  assert.equal(await b.js(`document.querySelector(".tools.named button").textContent`), "Select");
  await shot("74-simple");
});
