/** The start menu, the Basic window and the library with pictures. Run: node --test tests/ui/start.test.mjs */
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

let s, b;
const items = async () => (await s.call("state")).document.assemblies[0].instances;
before(async () => {
  s = await server(undefined, {}, true);
  b = await browser(s.url, { table: false });
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("a new person answers three questions and sees the start menu", async () => {
  await b.press("Start", "dialog");
  await b.until(`!document.querySelector("dialog") && !!document.querySelector(".home")`);
  assert.equal((await s.call("settings")).settings.full, false);
  // The keys of the drawing do nothing behind the menu
  await b.key("m", { code: "KeyM" });
  await b.press("Back to the robot", ".home");
  await b.until(`!document.querySelector("#opening")`);
});

test("the Basic window has the library, no table, and few numbers", async () => {
  assert.equal(await b.js(`!!document.querySelector(".left .tiles") && !document.querySelector(".bottom .tabs")`), true);
  await b.press("Check", ".ribbon");
  await b.until(`!!document.querySelector(".right .checks")`);
  await b.press("Check", ".ribbon");
  await b.until(`!document.querySelector(".right .checks")`);
});

test("one click adds a part next to the robot, without a movement of the camera", async () => {
  await b.until(`document.querySelectorAll(".component img").length > 3`);
  const add = `document.querySelectorAll(".component .add:not(:disabled)")`;
  await b.js(`${add}[0].click()`);
  for (let i = 0; i < 100 && (await items()).length < 1; i++) await wait(50);
  await b.until("view.batches.length > 0");
  await b.js(`window.flew = 0; const old = view.glide; view.glide = (...a) => (view.way && flew++, old.apply(view, a)); ${add}[1].click()`);
  for (let i = 0; i < 100 && (await items()).length < 2; i++) await wait(50);
  await wait(400);
  const all = await items();
  assert.equal(all.length, 2);
  assert.ok(all[1].transform.at[1] < all[0].transform.at[1], JSON.stringify(all.map((i) => i.transform.at)));
  assert.equal(await b.js("flew"), 0);
  await b.until(`document.querySelector("footer.status").textContent.includes("Parts: 2")`);
});

test("the sample robot opens from the start menu and is ready for the simulation", async () => {
  await b.press("Start menu", "header");
  // The parts of the tests before are not saved
  await b.js("window.confirm = () => true; 0");
  await b.press("Sample robot", ".home");
  for (let i = 0; i < 200 && (await items()).length < 200; i++) await wait(50);
  const { document } = await s.call("state");
  assert.equal(document.name, "2026 REBUILT robotu");
  assert.equal(document.mechanisms.filter((m) => m.type === "drivetrain").length, 1);
  await b.until(`!document.querySelector(".home")`, 60000);
  if (process.env.SHOTS) await wait(4000), await b.shot(`${process.env.SHOTS}/design.png`);
});

test("the KitBot opens from the start menu with its motors, wires and bumpers", async () => {
  await b.press("Start menu", "header");
  await b.press("KitBot 2026", ".home");
  let document;
  for (let i = 0; i < 200 && (document = (await s.call("state")).document).name !== "KitBot 2026"; i++) await wait(50);
  assert.equal(document.name, "KitBot 2026");
  await b.until(`!document.querySelector(".home")`, 60000);
  assert.deepEqual(document.mechanisms.map((m) => m.name), ["Drivetrain", "Launcher and intake", "Feeder"]);
  assert.ok(document.wires.length > 20);
  if (process.env.SHOTS) await wait(4000), await b.shot(`${process.env.SHOTS}/kitbot.png`);
});
