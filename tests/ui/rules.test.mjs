/** Rules of a season, calculators, repairs and strength in the window. Run: node --test tests/ui/rules.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { large } from "./robots.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b;
const state = () => s.call("state");
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `${name}.png`)));
const near = (a, b, by = 1e-3) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
async function becomes(check, what) {
  for (let i = 0; i < 200; i++) {
    const now = await state();
    if (check(now.document, now)) return now.document;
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
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined"));
const rows = (text, table = ".findings") => `[...document.querySelectorAll("${table} tr")].filter((r) => r.textContent.includes(${JSON.stringify(text)}))`;
const pick = (label, value) => b.js(`(() => { const x = document.querySelector('select[aria-label="${label}"]'); x.value = ${JSON.stringify(value)}; x.dispatchEvent(new Event("change", { bubbles: true })); })()`);
const chassis = async () => {
  await s.call("new", { name: "Rules", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await reload();
  await b.press("Checks", ".tabs");
};

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true } });
  await s.call("new", { name: "Rules", season: 2026 });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("bumpers are drawn with one button, and the rules show their text", async () => {
  await chassis();
  await b.until(`${rows("The robot has no bumpers")}.length === 1`);
  await b.js(`${rows("The robot has no bumpers")}[0].click()`);
  await b.until(`${rows("to protect the entire ROBOT PERIMETER")}.length === 1`);
  await shot("r01-no-bumpers");
  await b.js(`${rows("The robot has no bumpers")}[0].querySelector("button").click()`);
  await becomes((d) => d.assemblies.some((a) => a.make?.id === "bumper" || a.extra?.make?.id === "bumper" || a.name.startsWith("Bumpers")), "bumpers");
  await b.until(`${rows("Bumpers: thickness of the padding")}.length === 1`);
  await b.press("Facts of the robot", ".rules");
  await b.fill('css:[aria-label="Mass of the bumpers"]', "6.5", ".facts-form");
  await b.key("Enter");
  await becomes((d) => d.extra.facts?.bumper_kg === 6.5, "the mass of the bumpers");
  await b.until(`${rows("Weight with bumpers, without battery")}.length + ${rows("Weight with bumpers: some items")}.length === 1`);
  await shot("r02-bumpers");
  await b.press("Fit bumpers to the frame", ".rules");
  await wait(500);
  const d = (await state()).document;
  assert.equal(d.assemblies.filter((a) => a.name.startsWith("Bumpers")).length, 1);
});

test("the person chooses FTC, and types limits of a season without a manual", async () => {
  await pick("Season", "ftc-2026");
  await becomes((d) => d.season === 2026 && d.extra.program === "ftc", "FTC");
  await b.until(`${rows("Box for the start")}.length === 1 && ${rows("This season has no weight limit")}.length === 1`);
  await b.js(`${rows("Box for the start")}[0].click()`);
  await b.until(`${rows("fully self-contained within an 18 in.")}.length === 1`);
  assert.equal(await b.js(`[...document.querySelectorAll('[aria-label="Servos"]')].length`), 1);
  await shot("r03-ftc");
  await pick("Season", "2027");
  await becomes((d) => d.season === 2027 && !d.extra.program, "FRC 2027");
  await b.until(`document.querySelector('[aria-label="Frame perimeter"]')`);
  const type = async (label, value, key) => {
    await b.fill(`css:[aria-label="${label}"]`, value, ".facts-form");
    await b.key("Enter");
    await becomes((d) => d.extra.season_limits?.[key], label);
    await b.until(`document.querySelector('[aria-label="${label}"]').value !== ""`);
  };
  await type("Frame perimeter", "100in", "perimeter");
  await type("Bumper zone, lower edge", "2.5in", "zone_low");
  await type("Bumper zone, upper edge", "5.75in", "zone_high");
  await b.js(`[...document.querySelectorAll(".facts-form .check input")][0].click()`);
  const d = await becomes((d) => d.extra.season_limits?.zone_high && d.extra.season_limits.one_direction, "typed limits");
  near(d.extra.season_limits.perimeter, 2540);
  await b.until(`${rows("own limit")}.length >= 1`);
  await shot("r04-own-limits");
});
