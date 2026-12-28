/** Robots for the tests: robots.mjs small|large <path.frcdesign>. They use only own shapes and the library. */
import { server } from "./server.mjs";

const BASE = { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] };
const TURNED = [[0, 0, 0, 1], [0, Math.SQRT1_2, 0, Math.SQRT1_2], [Math.SQRT1_2, 0, 0, Math.SQRT1_2]];

/** Swerve chassis with an elevator and an arm */
export async function small(call, name = "Test robot") {
  await call("new", { name, season: 2026 });
  await call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await call("template", { template: { template: "elevator", height_mm: 650, width_mm: 400, travel_mm: 500, base_z_mm: 62, x_mm: 0 } });
  await call("template", { template: { template: "arm", length_mm: 420, pivot_z_mm: 420, x_mm: -180, min_deg: -20, max_deg: 100 } });
}

/** The small robot with gearboxes and 24 groups of plates, gears, shafts, bearings and screws: more than 600 placed items */
export async function large(call) {
  await small(call, "Large robot");
  const root = (await call("state")).document.root;
  const parts = [];
  const part = async (name, material, ...features) => {
    const r = await call("run", { command: { do: "put_part", part: { name, material, features: features.map((f, i) => ({ name: `Step ${i + 1}`, ...f })) } } });
    parts.push(r.touched[0]);
    return r.touched[0];
  };
  const hex = { shape: "hex", across_flats: 12.7 };
  const screw = await part("Screw 10-32", "steel", { type: "cylinder", frame: BASE, diameter: 7.8, length: 4.8, bore: { shape: "none" }, mode: "add" },
    { type: "cylinder", frame: { ...BASE, z: [0, 0, -1] }, diameter: 4.8, length: 19, bore: { shape: "none" }, mode: "add" });
  const spacer = await part("Spacer", "aluminium_6061", { type: "cylinder", frame: BASE, diameter: 19, length: 12.7, bore: hex, mode: "add" });
  for (let group = 0; group < 24; group++) {
    const width = 90 + 5 * group;
    const holes = Array.from({ length: 6 }, (_, i) => [-width / 2 + 10 + (i * (width - 20)) / 5, 22]).flatMap(([x, y]) => [[x, y], [x, -y]]);
    const plate = await part(`Plate ${group + 1}`, "aluminium_6061", { type: "box", frame: BASE, size: [width, 60, 6.35], mode: "add" },
      { type: "hole", frame: { ...BASE, origin: [0, 0, 6.35] }, points: holes, diameter: 5.1, depth: null }, { type: "fillet", edges: { type: "parallel", direction: [0, 0, 1] }, radius: 6 });
    const gear = await part(`Gear ${18 + group}`, "steel", { type: "gear", frame: BASE, teeth: 18 + group, module_mm: 1.27, width: 12.7, pressure_angle: 20, bore: hex });
    const instances = [];
    const put = (name, source, x, y, z) => instances.push({ name, source, transform: { at: [x, y, z], rotation: [0, 0, 0, 1] } });
    put("Plate A", { type: "part", id: plate }, 0, 0, 0);
    put("Plate B", { type: "part", id: plate }, 0, 0, 45);
    for (const [x, y] of holes) put("Screw", { type: "part", id: screw }, x, y, 51.35);
    for (const x of [-25, 25]) {
      put("Shaft", { type: "component", key: "wcp-hex-shaft-1-2", length: 70 }, x, 0, -8);
      put("Bearing", { type: "component", key: "ttb-bearing-1-2-hex" }, x, 0, -2);
      put("Spacer", { type: "part", id: spacer }, x, 0, 10);
      put("Gear", { type: "part", id: gear }, x, 0, 25);
    }
    put("Motor", { type: "component", key: group % 2 ? "wcp-kraken-x44" : "rev-neo-550" }, 0, 0, 52);
    const [column, row] = [group % 6, Math.floor(group / 6)];
    await call("run", { command: { do: "put_assembly", assembly: { name: `Group ${group + 1}`, instances, joints: [] }, place: {
      assembly: root, transform: { at: [-260 + column * 105, -230 + row * 150, 90 + 40 * (column % 2)], rotation: TURNED[group % 3] } } } });
  }
}

if (process.argv[1] === import.meta.filename) {
  const s = await server();
  await { small, large }[process.argv[2]](s.call);
  const a = await s.call("analysis");
  await s.call("save", { path: process.argv[3] });
  const scene = await s.call("scene");
  console.log(JSON.stringify({ items: scene.leaves.length, shapes: scene.shapes.length, mass_kg: a.mass.mass_kg }));
  s.stop();
  process.exit(0);
}
