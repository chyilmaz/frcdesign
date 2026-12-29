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
const menu = async (name) => b.menu(name);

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
  await b.press("Back to the robot", ".home");
});

test("a robot is built item by item", async () => {
  await s.call("new", { name: "Empty", season: 2026 });
  await b.js("readAgain()");
  await menu("Build a robot, item by item");
  const step = () => b.js(`document.querySelector(".task h4")?.textContent ?? ""`);
  const at = (name) => b.until(`document.querySelector(".task h4")?.textContent.startsWith(${JSON.stringify(name)})`);
  await at("The first tube");
  await shot("75-building");
  await b.press("Take the item", ".lesson");
  await at("Move a tube");
  await b.press("Take the item", ".lesson");
  await b.until(`document.querySelector(".task .num")?.textContent.startsWith("200")`);
  await shot("76-building-move");
  // The person moves it nearly there, and the program does the rest
  await b.js(`view.onMove({ at: [0, 188, 3], rotation: [0, 0, 0, 1] })`);
  await at("Close the front");
  await b.key("z", { code: "KeyZ", modifiers: 4 });
  await at("Move a tube");
  await b.press("Put it there", ".lesson");
  for (const name of ["Close the front", "Turn a tube", "The belly pan", "A swerve module", "Three more modules", "Three more modules (2)", "Three more modules (3)", "The battery", "Power distribution", "The robot computer"]) {
    await at(name);
    await wait(150);
    if ((await step()) === "A swerve module") await shot("77-building-module");
    await b.press("Put it there", ".lesson");
  }
  await at("Your robot can drive");
  await shot("78-built");
  assert.equal((await s.call("overlaps")).pairs.length, 0);
  assert.equal((await s.call("state")).document.assemblies[0].joints.length, 11);
  await b.press("Drive it", ".lesson");
  await b.until(`!!document.querySelector("main.sim")`);
  await wait(1200);
  await shot("79-built-drives");
  await b.press("Design", ".top");
});

test("a rule of the team is added in the settings and checked", async () => {
  await s.call("new", { name: "Rules", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i" } });
  await b.js("readAgain()");
  await b.press("Settings", ".top");
  await b.press("Work and checks", "dialog nav");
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
  await b.js(`document.querySelectorAll(".page details").forEach((d) => (d.open = true))`);
  await b.press("All tools and numbers", "dialog");
  await b.press("Close", "dialog");
  await b.until(`document.querySelectorAll(".bottom .tabs button").length < ${all}`);
  assert.deepEqual(await b.js(`[...document.querySelectorAll(".ribbon > * > button, .ribbon > button")].map((x) => x.textContent.replace(/\\d+$/, ""))`), ["Part", "Plate", "Make lighter", "Wires", "Check", "More"]);
  await shot("74-simple");
});
