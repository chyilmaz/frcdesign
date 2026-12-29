/** Drives the model with the real WPILib example "SwerveBot". Not a pass condition of the build: it needs WPILib on the computer.
 *
 * 1. Copy `wpilibjExamples/src/main/java/org/wpilib/examples/swervebot` of allwpilib into a GradleRIO project (2027.0.0-alpha-8 was used).
 * 2. In build.gradle: `wpi.sim.addWebsocketsServer().defaultEnabled = true`, then `./gradlew simulateExternalJava`.
 * 3. `JAVA_HOME=<jdk of WPILib> node tests/wpilib/swervebot.mjs <project>`
 */
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { server } from "../ui/server.mjs";

const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const project = resolve(process.argv[2]);
const lib = join(project, "build/jni/release");
const extension = readdirSync(lib).find((x) => x.includes("halsim_ws_server"));
const robot = spawn(join(project, "gradlew"), ["run", "--offline", "--console=plain", "-q"], { cwd: project, detached: true, env: { ...process.env, HALSIM_EXTENSIONS: join(lib, extension) }, stdio: ["ignore", "inherit", "inherit"] });
const s = await server();
const pad = (axes) => ({ axes: [...axes, 0, 0, 0].slice(0, 6), buttons: Array(17).fill(false), pov: -1 });
const state = async (seconds, axes) => {
  const data = await s.call("sim_step", { input: {}, seconds, pad: pad(axes) });
  return JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, new DataView(data).getUint32(0, true))));
};
/** Real time: the model runs with the program */
const hold = async (ms, axes) => {
  let x;
  for (const end = Date.now() + ms; Date.now() < end; await wait(20)) x = await state(0.02, axes);
  return x;
};
try {
  await s.call("new", { name: "SwerveBot", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 900, width_mm: 900, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await s.call("sim_start", { field: "practice" });
  let link;
  for (let i = 0; i < 60 && link?.status !== "connected"; i++) {
    await wait(1000);
    link = await s.call("sim_connect", { address: "127.0.0.1:3300" }).catch((e) => ({ error: String(e) }));
    for (let k = 0; k < 10 && link.status === "connecting"; k++) (await wait(200), (link = await s.call("sim_link")));
  }
  assert.equal(link.status, "connected", JSON.stringify(link));
  const first = await hold(1500, [0, 0]);
  link = await s.call("sim_link");
  console.log("devices:", Object.keys(link.devices).join(" "));
  console.log("map:", JSON.stringify(link.map.drive.map((p) => [p.motor?.device, p.sensor?.device])), JSON.stringify(link.map.steer.map((p) => [p.motor?.device, p.sensor?.device])));
  const ahead = await hold(900, [0, -1]);
  console.log("ahead:", ahead.velocity, "m/s; battery", ahead.battery_v, "V; way", ahead.robots[0].at[0] - first.robots[0].at[0], "m");
  // 1 + 3·3 V from the feedforward and (3 - v) from the encoder; the model without the encoder would drive with 12 V
  const encoder = (await s.call("sim_link")).devices;
  const rest = await hold(900, [0, 0]);
  console.log("released:", rest.speed, "m/s");
  const left = await hold(1800, [-0.7, 0]);
  console.log("left:", left.velocity, "m/s; wheels", left.robots[0].wheels.map((w) => Math.round((w[0] * 180) / Math.PI)));
  await hold(1500, [0, 0]);
  await hold(1500, [0.7, 0]);
  await hold(1200, [0, 0]);
  const turn = await hold(2500, [0, 0, 0.5]);
  const devices = (await s.call("sim_link")).devices;
  console.log("turn:", turn.spin, "rad/s; drive outputs", [1, 3, 5, 7].map((n) => devices[`PWM/${n}`]["<raw"] ?? devices[`PWM/${n}`]["<speed"]));
  assert.ok(ahead.velocity[0] > 2.6 && ahead.velocity[0] < 3.4, "about 3 m/s ahead");
  assert.ok(rest.speed < 0.2);
  assert.ok(left.velocity[1] > 1.5 && Math.abs(left.velocity[0]) < 0.25 * left.velocity[1], "to the left");
  // The example of 2027.0.0-alpha-8 gives the feedforward the speed before `optimize`, so in a turn two wheels work against the others.
  // With `driveFeedforward.calculate(velocity.velocity)` in SwerveModule.java the robot turns: run with --fixed then
  if (process.argv.includes("--fixed")) assert.ok(turn.spin < -1.8 && turn.spin > -2.4, "to the right; the feedforward of 1 V makes it faster than π/2 rad/s");
  console.log("messages:", (await s.call("sim_link")).received, "received,", (await s.call("sim_link")).sent, "sent;", Object.keys(encoder).length, "devices");
  console.log("ok");
} finally {
  s.stop();
  process.kill(-robot.pid);
}
