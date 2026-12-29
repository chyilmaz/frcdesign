/** Pictures of everything that can be made: makers.mjs <directory for pictures> [class or ID,ID] [data directory with parts] */
import { cpSync, symlinkSync } from "node:fs";
import { join, resolve } from "node:path";
import { browser, temporary, wait } from "./browser.mjs";
import { server } from "./server.mjs";
const [out, only = "template", parts] = process.argv.slice(2);
const data = temporary("frc-makers-");
if (parts) (cpSync(join(parts, "parts.json"), join(data, "parts.json")), symlinkSync(resolve(parts, "assets"), join(data, "assets")));
const s = await server(data);
await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en", theme: process.env.THEME ?? "" } });
const b = await browser(s.url, { width: 1700, height: 1150, scale: 1 });
const all = (await s.call("makers")).filter((d) => d.class !== "calc" && (only === "all" || d.class === only || only.split(",").includes(d.id)));
for (const d of all)
  for (const [i, p] of (d.presets ?? [{ name: "", values: {} }]).entries()) {
    await s.call("new", { name: d.name, season: 2026 });
    await s.call("make", { id: d.id, fields: p.values });
    await b.js("location.reload()");
    await wait(400);
    await b.until("document.documentElement.dataset.ready !== undefined", 60000);
    await b.until("view.batches.length > 0", 60000);
    await b.js(`for (const q of [".left", ".right", ".bottom"]) document.querySelector(q)?.style.setProperty("visibility", "hidden")`);
    for (const [name, from] of [["a", [-1, -1.3, 0.8]], ["b", [1.3, -0.9, 0.3]]]) {
      await b.js(`view.fit(${JSON.stringify(from)})`);
      await wait(700);
      await b.shot(join(out, `${d.id}${d.presets ? i : ""}-${name}.png`));
    }
    const o = await s.call("overlaps");
    console.log(d.id, p.name, "overlaps:", o.pairs.length, o.undecided, o.pairs.slice(0, 6).map((x) => `${x.names.join(" + ")} ${x.volume_mm3 | 0}`));
  }
await b.close();
s.stop();
process.exit(0);
