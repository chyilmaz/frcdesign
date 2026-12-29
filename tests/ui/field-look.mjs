/** Pictures of the field from some places, to compare with photographs: field-look.mjs [name of a place …]. Files go to $SHOTS. */
import { join } from "node:path";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

/** Eye and target in metres */
const PLACES = {
  side: [[8.3, -7.5, 3.9], [8.2, 4, 0.5]], hub: [[2.6, 1.6, 1.25], [4.6, 4.05, 1.1]], back: [[7.6, 2.2, 1.7], [4.6, 4.1, 1.1]], top: [[3.1, 4.4, 3.6], [4.7, 4, 1.4]],
  wall: [[4.2, 2.2, 1.5], [0, 3.6, 0.9]], outpost: [[2.4, 2.3, 1.3], [0, 0.7, 0.9]], outside: [[-2.4, 1.6, 2], [0.5, 2.6, 0.8]], trench: [[2.9, 1.9, 1.1], [4.7, 0.6, 0.4]],
  depot: [[1.9, 4.9, 1.1], [0.2, 6, 0.1]], red: [[13.4, 1.9, 1.3], [16.5, 4.6, 0.9]], floor: [[6.3, 2.2, 0.35], [9.2, 5, 0.2]],
};
const names = process.argv.slice(2).length ? process.argv.slice(2) : Object.keys(PLACES);
const s = await server();
const { settings } = await s.call("settings");
await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en", theme: process.env.THEME ?? "light", sim: { ...settings.sim, level: process.env.LEVEL ?? "high" } } });
await s.call("new", { name: "Sim", season: 2026 });
await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
const b = await browser(s.url, { width: 1500, height: 940, scale: 1 });
await b.until("document.documentElement.dataset.ready !== undefined");
await b.press("Simulation", ".top");
await b.until(`document.querySelector(".sim .hud") && document.querySelector(".sim").dataset.mode === "ready"`);
await b.press("Match", ".sim .tabs");
await b.press("Free", ".sim .bar");
await wait(500);
for (const name of names) {
  const [eye, to] = PLACES[name];
  await b.js(`simulation.view.camera.position.set(${eye}); simulation.view.controls.target.set(${to}); 0`);
  await wait(400);
  await b.shot(join(process.env.SHOTS, `field-${name}.png`));
}
await b.close();
s.stop();
process.exit(0);
