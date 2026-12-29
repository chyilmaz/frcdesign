/** Settings → Backup. Run: node --test tests/ui/backup.test.mjs */
import assert from "node:assert/strict";
import { mkdirSync, readdirSync, renameSync } from "node:fs";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, temporary, wait } from "./browser.mjs";
import { google } from "./google.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = temporary("frc-backup-");
let s, b, g;
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `t-${name}.png`)));
const closed = () => b.until(`!document.querySelector("dialog")`);
const field = (name, value) => b.fill(`css:[aria-label="${name}"]`, value, "dialog");
const names = async () => (await s.call("state")).document.assemblies[0].instances.map((i) => i.name);
const add = async (name) => {
  const root = (await s.call("state")).document.root;
  await s.call("run", { command: { do: "put_instance", assembly: root, instance: { name, source: { type: "component", key: "test-box" }, transform: { at: [0, 0, 0] } } } });
  await b.js("readAgain()");
};
const until = async (what, limit = 15000) => {
  for (const end = Date.now() + limit; !(await what()); await wait(100)) if (Date.now() > end) throw new Error(`not in time: ${what}`);
};
const settings = async () => {
  await b.press("Settings", ".top");
  await b.press("Backup", "dialog nav");
};
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    if (shots) await b.shot(join(shots, `t-FAIL-${name.slice(0, 24).replaceAll(/[ :]/g, "-")}.png`));
    throw e;
  }
});

before(async () => {
  g = await google();
  // Another home, so the real folder of Google Drive is not used
  mkdirSync(join(out, "Library/CloudStorage/GoogleDrive-team@example.org/My Drive"), { recursive: true });
  s = await server(undefined, { FRC_DRIVE: g.url, HOME: out });
  await s.call("settings").then((x) => s.call("set_settings", { settings: { ...x.settings, welcomed: true } }));
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  await b?.close();
  s?.stop();
  g?.stop();
});

test("the folder of Google Drive is offered, and a save makes a copy", async () => {
  await add("arm");
  // Windows has it on a drive of its own, which a test cannot make: there the folder is chosen without the button
  if (process.platform === "win32") {
    const { config } = await s.call("backup");
    await s.call("backup_set", { config: { ...config, folder: join(out, "Library/CloudStorage/GoogleDrive-team@example.org/My Drive") } });
  }
  await settings();
  if (process.platform !== "win32") await b.press("Use the folder of Google Drive", "dialog");
  await b.find("Back up now", "dialog");
  await s.call("save", { path: join(out, "Robot.frcdesign") });
  const place = join(out, "Library/CloudStorage/GoogleDrive-team@example.org/My Drive/FRCDesign backups");
  await b.until(`document.querySelector("dialog").textContent.includes("Last copy of this project")`);
  const [project] = readdirSync(place);
  assert.match(project, /^Robot \w{8}$/);
  assert.ok(readdirSync(join(place, project)).every((f) => /^\d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d UTC\.frcbackup$/.test(f)));
  await shot("30-backup");
});

test("a copy opens as a new project", async () => {
  await add("claw");
  await b.press("Restore a copy", "dialog");
  await b.find("Open", "dialog");
  await shot("31-copies");
  b.answer("");
  await b.press("Open", "dialog");
  await closed();
  b.answer(null);
  assert.deepEqual(await names(), ["arm"]);
  assert.equal((await s.call("state")).path, null);
});

test("a folder that is gone gives a warning at the top", async () => {
  const place = join(out, "Library/CloudStorage/GoogleDrive-team@example.org");
  renameSync(join(place, "My Drive"), join(place, "away"));
  await add("light");
  await s.call("save", { path: join(out, "Second.frcdesign") });
  await b.until(`document.querySelector(".chip.err")?.textContent === "Backup failed"`);
  await b.press("Backup failed", ".top");
  await b.until(`document.querySelector("dialog .err")?.textContent.includes("not there")`);
  await shot("32-failed");
  renameSync(join(place, "away"), join(place, "My Drive"));
  await b.press("Back up now", "dialog");
  await b.until(`!document.querySelector(".chip.err")`);
  await b.press("Turn off", "dialog");
  await b.find("Choose a folder", "dialog");
  const other = join(out, "other place");
  mkdirSync(other);
  b.answer(other);
  await b.press("Choose a folder", "dialog");
  await b.press("Other folder", "dialog");
  b.answer(null);
  await b.press("Turn off", "dialog");
});

test("Google Drive: the access is refused, then allowed", async () => {
  await b.press("css:details summary", "dialog");
  await field("Client ID", "team.apps.example");
  await field("Client secret", "part two");
  g.allow = false;
  await b.press("Connect", "dialog");
  await b.until(`document.querySelector("dialog .err")?.textContent.includes("not allowed")`);
  g.allow = true;
  await b.press("Connect", "dialog");
  await b.until(`document.querySelector("dialog").textContent.includes("Google Drive is connected.")`);
  await b.until(`document.querySelector("dialog").textContent.includes("Last copy of this project")`);
  await until(() => [...g.files.values()].some((f) => f.name.startsWith("Robot")));
  await shot("33-drive");
  const files = [...g.files.values()];
  assert.deepEqual(files.map((f) => f.name.replace(/ \d{4}-.*/, " …")), ["FRCDesign backups", "Robot …"]);
  assert.equal(files[1].parents[0], files[0].id);
});

test("Google Drive: old copies go to its trash and a copy opens", async () => {
  const { config } = await s.call("backup");
  await s.call("backup_set", { config: { ...config, keep: 3 } });
  for (const n of ["one", "two", "three", "four"]) {
    await add(n);
    await wait(1100);
    await s.call("backup_now");
  }
  const copies = [...g.files.values()].filter((f) => f.name.startsWith("Robot"));
  // The three newest stay; all are from one day (or two at midnight)
  assert.equal(copies.length, 5);
  assert.ok([1, 2].includes(copies.filter((f) => f.trashed).length));
  assert.ok(copies.slice(-3).every((f) => !f.trashed));
  await b.press("Restore a copy", "dialog");
  b.answer("");
  await b.press("Open", "dialog");
  await closed();
  b.answer(null);
  assert.deepEqual(await names(), ["arm", "light", "one", "two", "three", "four"]);
});

test("Google Drive: no connection, a removed access, and disconnecting", async () => {
  g.off = true;
  await add("five");
  await assert.rejects(s.call("backup_now"), /Google Drive refused \(503\)/);
  assert.equal((await s.call("backup")).warn, "failed");
  g.off = false;
  await s.call("backup_now");
  assert.equal((await s.call("backup")).warn, null);
  g.access.clear();
  await assert.rejects(s.call("backup_now"), /401/);
  await s.call("backup_now");
  g.refresh.clear();
  g.access.clear();
  await assert.rejects(s.call("backup_now"));
  await assert.rejects(s.call("backup_now"), /connect Google Drive again/);
  await settings();
  await b.press("Connect", "dialog");
  await b.until(`document.querySelector("dialog").textContent.includes("Google Drive is connected.")`);
  await b.press("Disconnect", "dialog");
  await b.find("Connect", "dialog");
  assert.equal(g.refresh.size, 0);
  assert.deepEqual(b.problems, []);
});
