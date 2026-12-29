/** Versions, merge, team and backup in the window. Run: node --test tests/ui/together.test.mjs */
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { cpSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server, teamServer } from "./server.mjs";

const shots = process.env.SHOTS;
const out = mkdtempSync(join(tmpdir(), "frc-together-"));
const path = join(out, "Robot.frcdesign");
let s, b;
/** Another person with an own computer, and the server of the team */
let s2, b2, team;
const names = async (of = s) => (await of.call("state")).document.assemblies[0].instances.map((i) => i.name).sort();
const shot = async (name, on = b) => shots && (await wait(400), await on.shot(join(shots, `t-${name}.png`)));
const closed = (on = b) => on.until(`!document.querySelector("dialog")`);
const menu = async (name, on = b) => (await on.press("Menu", ".top"), await on.press(name, ".popup"));
const text = (what, on = b) => on.js(`document.querySelector(${JSON.stringify(what)})?.textContent ?? ""`);
const ready = (on) => on.until("document.documentElement.dataset.ready !== undefined");
const rows = (what, on = b) => on.js(`document.querySelectorAll(${JSON.stringify(what)}).length`);

const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await text(".toast")}\n  log: ${(await s.call("log")).slice(-4).map((l) => l.text).join("; ")}`;
    if (shots) await b.shot(join(shots, `t-FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    if (shots && b2) await b2.shot(join(shots, `t-FAIL-${name.slice(0, 24).replaceAll(" ", "-")}-2.png`));
    throw e;
  }
});

/** A small robot without the slow parts of a template */
async function robot(of) {
  await of.call("new", { name: "Robot", season: 2026 });
  const root = (await of.call("state")).document.root;
  const plate = (name, x) => of.call("run", { command: { do: "put_part", part: { name, material: "aluminium_6061", features: [{ name: "Box", type: "box", size: [120, 80, 6], frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] } }] }, place: { assembly: root, transform: { at: [x, 0, 0], rotation: [0, 0, 0, 1] } } } });
  await plate("Base plate", 0);
  await plate("Arm plate", 150);
  await plate("Old bracket", 300);
}
const instance = async (name, of = s) => (await of.call("state")).document.assemblies[0].instances.find((i) => i.name === name);
const move = async (name, by, of = s) => {
  const i = await instance(name, of);
  await of.call("move", { paths: [[i.id]], by: { at: by, rotation: [0, 0, 0, 1] }, values: {} });
};
const rename = async (name, to, of = s) => of.call("run", { command: { do: "rename", id: (await instance(name, of)).id, name: to } });
const again = async (on = b) => (await on.js("readAgain()"), await wait(100));

before(async () => {
  s = await server();
  await s.call("settings").then(({ settings }) => s.call("set_settings", { settings: { ...settings, welcomed: true } }));
  await robot(s);
  b = await browser(s.url);
  await ready(b);
});
after(async () => {
  await b?.close();
  await b2?.close();
  for (const x of [s, s2, team]) x?.stop();
});

test("versions need a saved project, and a note keeps one", async () => {
  await menu("Versions");
  await b.until(`document.querySelector("dialog").textContent.includes("Save the project first")`);
  await b.key("Escape");
  await closed();
  await s.call("save", { path });
  await again();
  await menu("Versions");
  await b.fill("css:form input", "Week 1", "dialog");
  await b.press("Keep this version", "dialog");
  await b.until(`document.querySelector(".list [role=option]")?.textContent.includes("Week 1")`);
  await b.press("Close", "dialog");
  await closed();
});

test("two versions are compared in words and in 3D", async () => {
  await move("Arm plate", [40, 0, 0]);
  await rename("Base plate", "Floor plate");
  await s.call("run", { command: { do: "delete", ids: [(await instance("Old bracket")).id] } });
  const part = (await s.call("state")).document.parts[0];
  part.features[0].size = [140, 80, 6];
  await s.call("run", { command: { do: "put_part", part } });
  const root = (await s.call("state")).document.root;
  await s.call("run", { command: { do: "put_part", part: { name: "New gusset", material: "steel", features: [{ name: "Box", type: "box", size: [60, 60, 3] }] }, place: { assembly: root, transform: { at: [0, 120, 0], rotation: [0, 0, 0, 1] } } } });
  await s.call("save", { path: null });
  await again();
  await menu("Versions");
  await b.press("css:.list [role=option]:nth-of-type(2)", "dialog");
  await b.until(`document.querySelectorAll(".changes li").length === 6`);
  const words = await text(".changes");
  for (const x of ["moved by 40 mm", "Name: Base plate → Floor plate", "Box: Size: 120 × 80 × 6 mm → 140 × 80 × 6 mm", "New gusset", "Old bracket"]) assert.ok(words.includes(x), `${x} is not in ${words}`);
  await shot("01-versions");
  await b.press("Show in 3D", "dialog");
  await closed();
  await b.until(`document.querySelector(".legend") && view.data.leaves.length === 4`);
  await b.js("view.fit([-1, -1.3, 1.2])");
  await shot("02-compare-3d");
  await b.press("Back to the list", ".legend");
  await b.until(`document.querySelectorAll(".changes li").length === 6`);
  assert.equal(await b.js("view.data.leaves.length"), 3);
});

test("a restored version can be undone, and work of two versions is merged", async () => {
  await b.press("Restore", "dialog");
  await closed();
  assert.deepEqual(await names(), ["Arm plate", "Base plate", "Old bracket"]);
  await b.press("Undo", ".top");
  await b.until(`document.querySelector(".left").textContent.includes("Floor plate")`);
  await s.call("redo");
  await move("Arm plate", [0, 0, 25]);
  await s.call("save", { path: null });
  await again();
  await menu("Versions");
  await b.press("css:.list [role=option]:nth-of-type(2)", "dialog");
  await b.press("Merge into the project", "dialog");
  await b.until(`document.querySelector(".question")`);
  assert.equal(await rows(".question"), 1);
  assert.match(await text(".question"), /Arm plate.*moved by 25 mm.*moved by 40 mm/);
  await shot("03-merge");
  assert.equal(await b.js(`[...document.querySelectorAll("dialog footer button")].at(-1).disabled`), true);
  await b.press("css:.sides button:last-child", "dialog");
  await b.until(`document.querySelector(".sides [aria-checked=true]")`);
  await b.press("Show in 3D", "dialog");
  await b.until(`document.querySelector(".legend")`);
  await b.press("Back to the list", ".legend");
  await b.until(`document.querySelector(".sides [aria-checked=true]")`);
  await b.press("Merge", "dialog footer");
  await closed();
  assert.deepEqual(await names(), ["Arm plate", "Floor plate", "New gusset"]);
  assert.deepEqual((await instance("Arm plate")).transform.at.map(Math.round), [190, 0, 0]);
});

test("a copy of the folder from another person is merged", async () => {
  await s.call("save", { path: null });
  const copy = join(out, "Copy.frcdesign");
  cpSync(path, copy, { recursive: true });
  const other = await server();
  await other.call("open", { path: copy });
  await rename("New gusset", "Gusset of Ada", other);
  await other.call("save", { path: null });
  other.stop();
  await again();
  await menu("Versions");
  b.answer(copy);
  await b.press("Merge another copy", "dialog");
  await b.until(`document.querySelector("dialog h2").textContent.includes("Copy.frcdesign")`);
  b.answer(null);
  await b.press("Merge", "dialog footer");
  await closed();
  assert.ok((await names()).includes("Gusset of Ada"));
});

/** Settings → Team → address */
async function connect(on, code) {
  await on.press("Settings", ".top");
  await on.press("Team", "dialog .tabs");
  await field(on, "Address of the server", team.url);
  await on.press("Continue", "dialog");
  await on.until(`document.querySelector('dialog [aria-label="Password"]')`);
  if (code) await on.press("I have a code", "dialog");
}
const field = (on, name, value) => on.fill(`css:[aria-label="${name}"]`, value, "dialog");
const chip = (what, on = b) => on.until(`document.querySelector(".chip")?.textContent.includes(${JSON.stringify(what)})`);
const state = (what, on = b) => on.until(`document.querySelector("dialog b")?.textContent === ${JSON.stringify(what)}`);

test("accounts: the first one, an invitation, and the second person", async () => {
  team = await teamServer();
  await connect(b, false);
  assert.match(await text("dialog"), /This server is new/);
  await field(b, "Code", team.code());
  await field(b, "Name for signing in", "ada");
  await field(b, "Name that others see", "Ada");
  await field(b, "Password", "password of Ada");
  await field(b, "Password again", "password of Eve");
  await b.press("Use the code", "dialog");
  await b.until(`document.querySelector(".toast")?.textContent.includes("not the same")`);
  await field(b, "Password again", "password of Ada");
  await shot("10-code");
  await b.press("Use the code", "dialog");
  await b.press("Accounts", "dialog");
  await field(b, "Who gets the invitation", "Bora");
  await b.press("Invite", "dialog");
  const code = await b.until(`document.querySelector(".code code")?.textContent`);
  await b.press("Copy", "dialog");
  await b.until(`document.querySelector(".toast")?.textContent === "Copied"`);
  assert.match(code, /^[0-9A-Z]{5}(-[0-9A-Z]{5}){3}$/);
  await b.js(`document.querySelector(".accounts").scrollIntoView()`);
  await shot("11-accounts");

  s2 = await server();
  await s2.call("settings").then(({ settings }) => s2.call("set_settings", { settings: { ...settings, welcomed: true } }));
  b2 = await browser(s2.url);
  await ready(b2);
  await connect(b2, true);
  await field(b2, "Code", code);
  await field(b2, "Name for signing in", "bora");
  await field(b2, "Name that others see", "Bora");
  await field(b2, "Password", "password of Bora");
  await field(b2, "Password again", "password of Bora");
  await b2.press("Use the code", "dialog");
  await b2.find("Projects of the team", "dialog");
  await b2.press("Change password", "dialog");
  await field(b2, "Old password", "password of Bora");
  await field(b2, "New password", "new password of Bora");
  await b2.press("Change", "dialog");
  await b2.until(`document.querySelector(".toast")?.textContent.includes("password is changed")`);
  await b2.press("Sign out", "dialog");
  await b2.press("Continue", "dialog");
  await field(b2, "Name for signing in", "bora");
  await field(b2, "Password", "new password of Bora");
  await b2.press("css:form button.main", "dialog");
  await b2.find("Projects of the team", "dialog");
  // Codes and rights
  await field(b, "Who gets the invitation", "Eve");
  await b.press("Invite", "dialog");
  await b.until(`/Eve invited/.test(document.querySelector(".accounts table").textContent) && !/Bora invited/.test(document.querySelector(".accounts table").textContent)`);
  await b.press("css:.accounts tr:last-child button", "dialog");
  await b.until(`![...document.querySelectorAll(".accounts button")].some((x) => x.textContent === "Take back")`);
  const rights = 'document.querySelector(".accounts select")';
  for (const r of ["admin", "off", "member"]) {
    await b.choose(".accounts select", r);
    await b.until(`${rights}.value === "${r}"`);
  }
  // Switching the account off ended the session of Bora
  await b2.press("Projects of the team", "dialog");
  await b2.find("Continue", "dialog");
  await b.press("css:.accounts tr:nth-child(2) button", "dialog");
  const reset = await b.until(`document.querySelector(".code p").textContent.includes("Bora") && document.querySelector(".code code").textContent`);
  await b2.press("Continue", "dialog");
  await b2.press("Other server", "dialog");
  await b2.press("Continue", "dialog");
  await b2.press("I have a code", "dialog");
  await field(b2, "Code", reset);
  await field(b2, "Password", "password after reset");
  await field(b2, "Password again", "password after reset");
  await b2.press("Use the code", "dialog");
  await b2.until(`document.querySelector("dialog .tabs")?.textContent.includes("Projects of the team")`);
  await b.press("Close", "dialog");
  await closed();
});

test("a project is shared, opened, sent and taken", async () => {
  await chip("Team");
  await b.press("css:.chip", ".top");
  await b.find("Share this project", "dialog");
  await shot("12-share");
  await b.press("Share this project", "dialog");
  await state("Up to date");
  await b.press("Close", "dialog");
  await chip("Up to date");

  await b2.press("Projects of the team", "dialog");
  await b2.until(`document.querySelector("dialog .short [role=option]")?.textContent.includes("Ada")`);
  b2.answer(join(out, "Bora.frcdesign"));
  await b2.press("css:.short [role=option]", "dialog");
  await closed(b2);
  await chip("Up to date", b2);
  assert.deepEqual(await names(s2), await names());
  await b2.until(`!document.querySelector(".top h1 i")`);

  await rename("Floor plate", "Floor of Bora", s2);
  await again(b2);
  await chip("Changes to send", b2);
  await b2.press("css:.chip", ".top");
  await field(b2, "What did you change?", "a better name");
  await b2.press("Send changes", "dialog");
  await state("Up to date", b2);

  await b.press("css:.chip", ".top");
  await state("There is a newer version");
  await shot("13-newer");
  await b.press("Get changes", "dialog");
  await state("Up to date");
  assert.ok((await names()).includes("Floor of Bora"));
  await b.press("css:.short [role=option]", "dialog");
  await b.until(`document.querySelector(".changes")?.textContent.includes("Name: Floor plate → Floor of Bora")`);
  await shot("14-history");
  await b.press("Show in 3D", "dialog");
  await b.press("Back to the list", ".legend");
  await b.press("Members", "dialog");
  await b.until(`document.querySelectorAll("dialog .short select").length === 3`);
  await shot("15-members");
  const role = (label, value) => b.choose(`[aria-label="${label}"]`, value);
  await role("Add a person", await b.js(`document.querySelector('[aria-label="Add a person"] option:last-child').value`));
  await b.until(`document.querySelector('[aria-label="Bora"]')?.value === "edit"`);
  await role("Everyone of the team", "read");
  await b.until(`document.querySelector('[aria-label="Everyone of the team"]').value === "read"`);
  await role("Bora", "read");
  await b.until(`document.querySelector('[aria-label="Bora"]').value === "read"`);
  await b2.press("Close", "dialog");
  await b2.press("css:.chip", ".top");
  await b2.until(`document.querySelector("dialog").textContent.includes("You can look at this project")`);
  await role("Bora", "edit");
  await b2.press("Close", "dialog");
  await b2.press("css:.chip", ".top");
  await b2.until(`!document.querySelector("dialog").textContent.includes("You can look at this project")`);
  await b.press("Close", "dialog");
  await closed();
});

test("the panel of an item tells who changed it", async () => {
  await b.press("Floor of Bora", ".left");
  await b.until(`document.querySelector(".who")?.textContent.includes("a better name")`);
  assert.match(await text(".who"), /^Bora.*a better name.*Ada/);
  await shot("16-who");
});

test("the same item on both sides opens the merge", async () => {
  await rename("Arm plate", "Arm of Bora", s2);
  await again(b2);
  await field(b2, "What did you change?", "arm");
  await b2.press("Send changes", "dialog");
  await state("Up to date", b2);
  await rename("Arm plate", "Arm of Ada");
  await again();
  await b.press("css:.chip", ".top");
  await state("Changes on both sides");
  await b.press("Get changes", "dialog");
  await b.until(`document.querySelector("dialog h2").textContent.includes("Bora (3)")`);
  await shot("17-merge");
  await b.press("All theirs", "dialog");
  await b.until(`document.querySelector(".sides button:last-child").ariaChecked === "true"`);
  await b.press("Cancel", "dialog footer");
  await b.press("Get changes", "dialog");
  await b.press("All mine", "dialog");
  await b.press("Merge", "dialog footer");
  await closed();
  await chip("Changes to send");
  assert.ok((await names()).includes("Arm of Ada"));
});

test("without a connection the work goes on and is sent later", async () => {
  const port = new URL(team.url).port;
  team.child.kill();
  await wait(200);
  await b.press("css:.chip", ".top");
  await state("Offline");
  await field(b, "What did you change?", "offline");
  await b.press("Send changes", "dialog");
  await b.until(`document.querySelector("dialog").textContent.includes("A version waits to be sent.")`);
  await shot("18-offline");
  await b.press("Close", "dialog");
  await chip("Offline");
  team = await teamServer({ data: team.data, port });
  await b.press("css:.chip", ".top");
  await state("Up to date");
  assert.match(await text(".short [role=option]"), /offline.*4 · Ada/);
  await b.press("css:.short [role=option]:nth-of-type(3)", "dialog");
  await b.press("Bring back this version", "dialog");
  await closed();
  assert.ok((await names()).includes("Arm plate"));
  await s.call("undo");
  await again();
});

test("a teammate sees which files are missing", async () => {
  const file = join(out, "bracket.step");
  const data = "ISO-10303-21; a file of the team";
  writeFileSync(file, data);
  const sha256 = createHash("sha256").update(data).digest("hex");
  await s2.call("run", { command: { do: "put_part", part: { name: "Bracket", material: "steel", features: [{ name: "Bracket", type: "step", sha256, file_name: "bracket.step" }] } } });
  await b2.until(`document.querySelector(".missing summary")?.textContent.includes("1")`);
  await b2.press("css:.missing summary", "dialog");
  await b2.find("Add a STEP file", "dialog");
  await shot("19-missing", b2);
  b2.answer(file);
  await b2.press("Add a STEP file", "dialog");
  await b2.until(`!document.querySelector(".missing")`);
  const root = (await s2.call("state")).document.root;
  await s2.call("run", { command: { do: "put_instance", assembly: root, instance: { name: "Motor", source: { type: "component", key: "part-of-ada" }, transform: { at: [0, 0, 0] } } } });
  await b2.press("css:.missing summary", "dialog");
  await b2.press("Parts folder", "dialog");
  await b2.until(`document.querySelector("dialog h2").textContent !== "Team"`);
  await b2.key("Escape");
  await closed(b2);
});

test("a project goes to the trash of the server and comes back", async () => {
  await b.press("css:.chip", ".top");
  await b.press("Members", "dialog");
  b.answer("");
  await b.press("Delete on the server", "dialog");
  await b.press("Bring back", "dialog");
  await b.until(`document.querySelector("dialog .short [role=option]")`);
  assert.equal((await s.call("team")).state, "none");
  await b.press("Close", "dialog");
  await b.press("Settings", ".top");
  await b.press("Team", "dialog .tabs");
  await b.press("Sign out everywhere", "dialog");
  await b.find("Continue", "dialog");
  b.answer(null);

  // The project is there again, so Bora disconnects the own copy
  await menu("Team", b2);
  b2.answer("");
  await b2.press("Disconnect", "dialog");
  await b2.find("Share this project", "dialog");
  b2.answer(null);
  assert.equal((await s2.call("team")).link, null);
  assert.deepEqual(b.problems.concat(b2.problems), []);
});
