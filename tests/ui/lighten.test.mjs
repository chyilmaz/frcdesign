/** Pockets that make a plate lighter. Run: node --test tests/ui/lighten.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b, id;
const shot = async (name) => shots && (await wait(450), await b.shot(join(shots, `${name}.png`)));
const part = async () => (await s.call("state")).document.parts[0];
const hole = (points, diameter) => ({ name: `Holes ${diameter}`, type: "hole", frame: { origin: [0, 0, 6.35], z: [0, 0, 1], x: [1, 0, 0] }, points, diameter });

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en" } });
  const plate = { name: "Side plate", material: "aluminium_6061", features: [
    { name: "Plate", type: "box", size: [420, 260, 6.35] },
    hole([[70, 130], [200, 150], [330, 110]], 28.58),
    hole([[15, 15], [405, 15], [405, 245], [15, 245], [210, 15], [210, 245], [260, 60], [130, 60]], 5.1),
  ] };
  await s.call("run", { command: { do: "put_part", part: plate, place: { assembly: (await s.call("state")).document.root } } });
  id = (await part()).id;
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined && view.batches.length > 0");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("pockets are cut, changed, made again and removed in the window", async () => {
  await b.press("Side plate", ".left");
  await b.press("Make lighter", ".right");
  await shot("80-lighten");
  await b.press("Cut pockets", ".right");
  await b.until(`document.querySelector(".lighten .saved")?.textContent.includes("%")`);
  const saved = () => b.js(`parseInt(document.querySelector(".lighten .saved").textContent.replace(/[^0-9]/g, ""))`);
  const first = await saved();
  assert.ok(first > 30, `${first}`);
  await shot("81-ribs");
  await b.js(`(() => { const e = document.querySelector("[aria-label=Lightness]"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, "1"); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await b.js(`document.querySelector("[aria-label=Lightness]").dispatchEvent(new PointerEvent("pointerup", { bubbles: true }))`);
  await b.until(`parseInt(document.querySelector(".lighten .saved").textContent.replace(/[^0-9]/g, "")) > ${first}`);
  await shot("82-lightest");
  for (const n of [2, 3, 4]) {
    await b.press(`css:.lighten .cards button:nth-child(${n})`, ".right");
    await b.until(`document.querySelector(".lighten .cards button:nth-child(${n})").ariaPressed === "true" && !document.querySelector(".lighten .busy") && !!document.querySelector(".lighten .saved")`);
    await shot(`83-pattern-${n}`);
  }
  await b.press("css:.lighten .cards button:first-child", ".right");
  await b.until(`document.querySelector(".lighten .cards button:first-child").ariaPressed === "true" && !document.querySelector(".lighten .busy")`);
  assert.equal((await part()).features.length, 4);

  await s.call("run", { command: { do: "put_feature", part: id, feature: hole([[290, 190]], 12) } });
  await b.js("readAgain()");
  await b.press("Make them again", ".right");
  await b.until(`!document.querySelector(".lighten .note")`);
  assert.equal((await s.call("pockets", { part: id }))[0].old, false);
  await b.press("Remove pockets", ".right");
  await b.until(`!document.querySelector(".lighten .saved")`);
  assert.equal((await part()).features.length, 4);
});
