/** Electrical devices for the test robots of robots.mjs. Also: wired.mjs <directory for pictures> [data directory with parts], pictures and times of the wires */
import { cpSync, mkdtempSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { browser, wait } from "./browser.mjs";
import { large, small } from "./robots.mjs";
import { server } from "./server.mjs";

const Q = { flat: [0, 0, 0, 1], turned: [0, 0, Math.SQRT1_2, Math.SQRT1_2] };
const PAN = 60;

/** On the belly pan and on moving parts of the small robot. Gives the instances by name. */
export async function electronics(call, { radio = true, real = false } = {}) {
  const d = (await call("state")).document;
  const put = (assembly, name, key, at, rotation = Q.flat) => ({ do: "put_instance", assembly, instance: { name, source: { type: "component", key }, transform: { at, rotation } } });
  const root = d.root;
  const commands = [
    // The battery lies on its side in the file of the maker
    real ? put(root, "Battery", "mk-es17-12", [44, 0, PAN + 83.4], [0.5, 0.5, 0.5, 0.5]) : put(root, "Battery", "mk-es17-12", [82, 0, PAN], Q.turned),
    put(root, "Main breaker", "bussmann-cb285-120", [75, -150, PAN]), put(root, "PDH", "rev-pdh", [-78, 0, PAN], Q.turned),
    put(root, "roboRIO", "ni-roborio-2", [232, 0, PAN]), ...(radio ? [put(root, "Radio", "vivid-vh-109", [75, 200, PAN], Q.turned)] : []), put(root, "RSL", "allen-bradley-rsl-855pb", [337.3, 0, 110.8]),
    put(root, "Intake controller", "rev-spark-max", [-75, 200, PAN]), put(root, "Pigeon", "ctre-pigeon-2", [-75, -200, PAN]),
  ];
  await call("run", { command: { do: "batch", label: "Electronics", commands } });
  // Motors on the carriage and on the arm go with them
  for (const [assembly, on, name, key, at] of [["Elevator", "Carriage", "Intake motor", "rev-neo-v1-1", [60, 0, 40]], ["Arm", "Arm", "Claw motor", "wcp-kraken-x44", [150, 45, 0]]]) {
    const a = d.assemblies.find((x) => x.name === assembly);
    const base = a.instances.find((i) => i.name === on);
    const r = await call("run", { command: put(a.id, name, key, base.transform.at.map((v, i) => v + at[i])) });
    await call("run", { command: { do: "put_joint", assembly: a.id, joint: { name: "Fixed", kind: "fixed", parent: base.id, child: r.touched[0], origin: [0, 0, 0], axis: [0, 0, 1] } } });
  }
  const now = (await call("state")).document;
  return Object.fromEntries(now.assemblies.flatMap((a) => a.instances).map((i) => [i.name, i]));
}

export async function wire(call) {
  const r = await call("wires_propose");
  if (r.proposal.command) await call("run", { command: r.proposal.command });
  return r;
}

if (process.argv[1] === import.meta.filename) {
  const [out, parts] = process.argv.slice(2);
  const data = mkdtempSync(join(tmpdir(), "frc-wired-"));
  if (parts) (cpSync(join(parts, "parts.json"), join(data, "parts.json")), symlinkSync(join(parts, "assets"), join(data, "assets")));
  const s = await server(data);
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en", theme: process.env.THEME ?? "" } });
  await (process.env.ROBOT === "large" ? large : small)(s.call);
  await electronics(s.call, { real: !!parts });
  // Motors with controllers beside the frame, four wires for each pair
  const { root: on } = (await s.call("state")).document;
  const more = Array.from({ length: +(process.env.MORE ?? 0) }, (_, i) => [["Controller", "rev-spark-max", 0], ["Motor", "rev-neo-v1-1", 90]].map(([name, key, x]) => (
    { do: "put_instance", assembly: on, instance: { name: `${name} ${i + 1}`, source: { type: "component", key }, transform: { at: [x - 45, (i - 2) * 80, 760], rotation: Q.flat } } }))).flat();
  if (more.length) await s.call("run", { command: { do: "batch", label: "More", commands: more } });
  const { proposal, found } = await wire(s.call);
  console.log(found.map((d) => `${d.name}: ${d.role}`).join("\n"));
  console.log(proposal.wires.map((w) => `${w.name} | ${w.kind ?? "power"} | ${w.channel ?? ""} ${w.breaker_a ?? ""} ${w.awg ?? ""}`).join("\n"), JSON.stringify(proposal.missing), JSON.stringify(proposal.notes));
  const scene = await s.call("scene");
  for (let i = 0; i < 2; i++) {
    const t = performance.now();
    const w = await s.call("wires");
    console.log(`${scene.leaves.length} items, ${w.wires.length} wires, request ${(performance.now() - t).toFixed(0)} ms, search ${w.ms.toFixed(1)} ms, ${w.spots} places, ${w.clips.length} clips, ${w.grommets.length} rings, no way: ${w.lost.length}`);
  }
  // A wire that turns back on itself looks wrong
  for (const w of (await s.call("wires")).wires) {
    const way = w.points.slice(1).map((p, i) => p.map((v, k) => v - w.points[i][k])).map((v) => [v, Math.hypot(...v)]).filter(([, l]) => l > 0.01);
    const sharp = way.slice(1).findIndex(([v, l], i) => v.reduce((n, x, k) => n + x * way[i][0][k], 0) / l / way[i][1] < -0.5);
    if (sharp >= 0) console.log("sharp turn:", proposal.wires.find((x) => x.id === w.wire).name, w.points.map((p) => p.map(Math.round).join()).join(" "));
  }
  // Another place of one device makes a new search with the known shapes
  const { root } = (await s.call("state")).document;
  const rio = proposal.wires.find((w) => w.to.port === "RIO").from.instance;
  const times = [];
  for (let i = 1; i <= 8; i++) {
    await s.call("run", { command: { do: "move", assembly: root, instances: [rio], by: { at: [0, 0, i % 2 ? 0.5 : -0.5], rotation: [0, 0, 0, 1] } } });
    times.push((await s.call("wires")).ms.toFixed(1));
  }
  console.log("again after a change:", times.join(" "), "ms");
  const a = await s.call("analysis");
  const d = (await s.call("state")).document;
  for (const l of a.wires) console.log(`${d.wires.find((w) => w.id === l.wire).name}: ${l.length_mm} mm ${l.routed ? "" : "ESTIMATE "}${l.estimated_end ? "end? " : ""}${l.loss_v?.toFixed(2) ?? ""}`);
  console.log(a.findings.filter((f) => f.level !== "pass").map((f) => `${f.level} ${f.code} ${f.detail}`).join("\n"), a.mass.wires_kg);
  const b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.until("view.wires.about.wires > 0");
  await b.js(`[...document.querySelectorAll(".tabs button")].find((x) => x.textContent.startsWith("Wiring")).click()`);
  for (const [name, from, zoom] of [["a", [-1, -1.3, 0.9], 1], ["b", [1, 0.6, 0.6], 1], ["top", [0, -0.001, 1], 1], ["near", [0.3, -0.5, 1], 0.45]]) {
    await b.js(`(view.fit(${JSON.stringify(from)}), view.camera.position.sub(view.controls.target).multiplyScalar(${zoom}).add(view.controls.target), view.controls.update(), view.invalidate())`);
    await wait(900);
    await b.shot(join(out, `wired-${name}.png`));
  }
  console.log(JSON.stringify(await b.js("({ ...view.about(), ...view.wires.about })")), b.problems);
  await b.close();
  s.stop();
  process.exit(0);
}
