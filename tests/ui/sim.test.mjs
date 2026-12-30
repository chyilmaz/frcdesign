/** The simulation screen: keyboard, a faked gamepad, all panels and a robot program. Run: node --test --test-force-exit tests/ui/sim.test.mjs */
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { program } from "./program.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = mkdtempSync(join(tmpdir(), "frc-sim-"));
let s, b;
const shot = async (name) => shots && (await wait(300), await b.shot(join(shots, `${name}.png`)));
const sim = () => b.js("simulation.state()");
const mode = () => b.js(`document.querySelector(".sim").dataset.mode`);
const mechanisms = async () => (await s.call("state")).document.mechanisms;
const drivetrain = async () => (await mechanisms()).find((m) => m.type === "drivetrain");
const tab = async (name) => (await b.js(`document.querySelector('.sim .tabs [aria-selected="true"]')?.textContent`)) !== name && b.press(name, ".sim .tabs");
const at = (x) => x.robots[0].at;
/** The state of the start again, after the page has the new robot */
const again = async () => {
  const old = await b.js("simulation.state()?.t ?? 0");
  await b.press("Start again", ".sim .bar");
  await b.until(`document.querySelector(".sim").dataset.mode === "ready" && !document.querySelector(".sim .timeline")`);
  return old;
};
const start = async () => {
  await b.press("Start", ".sim .bar");
  await b.until(`document.querySelector(".sim").dataset.mode === "run" && simulation.state()?.t < 3`);
};
const until = async (check, what, limit = 15000) => {
  for (const end = Date.now() + limit; Date.now() < end; await wait(50)) if (await check()) return;
  throw new Error(`not in ${limit} ms: ${what}`);
};
/** Holds a key for this time of the simulation, which is slower than the clock when the computer draws too slowly */
const held = async (key, seconds) => {
  const k = { key, code: `Key${key.toUpperCase()}`, windowsVirtualKeyCode: key.toUpperCase().charCodeAt(0) };
  const { t } = await sim();
  await b.send("Input.dispatchKeyEvent", { type: "keyDown", ...k, text: key });
  await until(async () => (await sim()).t > t + seconds, `${seconds} s`);
  await b.send("Input.dispatchKeyEvent", { type: "keyUp", ...k });
};
const option = (label, value) => b.choose(`.sim [aria-label="${label}"]`, value);

const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`(document.querySelector(".toast")?.textContent ?? "") + (document.querySelector(".sim [role=alert]")?.textContent ?? "")`)} ${JSON.stringify(await sim())?.slice(0, 900)}`;
    if (shots) await b.shot(join(shots, `FAIL-sim-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});

/** A gamepad that the test holds */
const fake = () => b.js(`(() => { window.pads = []; navigator.getGamepads = () => pads;
    window.pad = (id, axes = [0, 0, 0, 0], down = []) => pads = [{ id, connected: true, mapping: "standard", axes, buttons: Array.from({ length: 17 }, (_, i) => ({ pressed: down.includes(i), value: +down.includes(i) })) }]; })()`);

before(async () => {
  s = await server();
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en" } });
  await s.call("new", { name: "Sim", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await s.call("template", { template: { template: "elevator", height_mm: 650, width_mm: 400, travel_mm: 500, base_z_mm: 62, x_mm: 0 } });
  const { document } = await s.call("state");
  const joint = document.assemblies.flatMap((a) => a.joints ?? []).find((j) => j.kind === "slider");
  await s.call("run", { command: { do: "put_mechanism", mechanism: { name: "Lift", type: "elevator", motor: "wcp-kraken-x60", motors: 1, ratio: 9, spool_diameter_mm: 40, load_kg: 5, travel_mm: 500, joint: joint.id } } });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await fake();
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("the switch at the top opens the field with the drawn robot", async () => {
  await b.press("css:.play", ".top");
  await b.until(`document.querySelector(".sim .hud") && document.querySelectorAll(".sim .phases li").length === 8`);
  await until(async () => (await mode()) === "ready", "the start");
  await shot("30-field");
  await b.js(`document.querySelector(".sim details summary").click()`);
  assert.ok(await b.js(`document.querySelectorAll(".sim .sources a[href^='https://']").length`) >= 2, "each number has a source");
});

test("the keys drive, the robot stops, and slow is slow", async () => {
  await start();
  const from = at(await sim());
  await held("s", 0.7);
  const to = at(await sim());
  assert.ok(from[0] - to[0] > 0.7, `${from} to ${to}`);
  await until(async () => (await sim()).speed < 0.02, "the robot stops");
  const y = at(await sim())[1];
  await held("a", 0.4);
  assert.ok(at(await sim())[1] > y + 0.1, "swerve drives sideways");
  const turned = (x) => 2 * Math.atan2(x.robots[0].rotation[2], x.robots[0].rotation[3]);
  const yaw = turned(await sim());
  await held("q", 0.5);
  const by = turned(await sim()) - yaw;
  assert.ok(Math.atan2(Math.sin(by), Math.cos(by)) > 0.2, `turns left: ${by}`);
  await b.js(`dispatchEvent(new KeyboardEvent("keydown", { code: "ShiftLeft", key: "Shift" }))`);
  let most = 0;
  let drives = true;
  const d = held("d", 0.9).finally(() => (drives = false));
  while (drives) (most = Math.max(most, (await sim()).speed), await wait(40));
  await d;
  await b.js(`dispatchEvent(new KeyboardEvent("keyup", { code: "ShiftLeft", key: "Shift" }))`);
  assert.ok(most > 0.5 && most < 1.6, `35 % of 3.9 m/s: ${most}`);
});

test("aim and shoot bring the pieces into the hub", async () => {
  await again();
  await start();
  await b.press("Follow", ".sim .bar");
  await b.key("s", { code: "KeyS", hold: 500 });
  const g = b.key("g", { code: "KeyG", hold: 8000 });
  const space = b.key(" ", { code: "Space", hold: 8000 });
  await until(async () => (await sim()).counts.shots >= 3, "shots");
  await shot("31-shots");
  await Promise.all([g, space]);
  const x = await sim();
  assert.ok(x.counts.shots === 8 && x.score[0] >= 7, JSON.stringify([x.counts, x.score]));
  await until(async () => (await b.js(`document.querySelector('.sim [aria-label="Blue points"] b').textContent`)) === String((await sim()).score[0]), "the points in the window");
});

test("ways of the pieces fade, the wheel moves the camera away, and the intake runs by itself", async () => {
  await until(async () => (await b.js("simulation.view.shots.about().lines")) === 0 && (await b.js("simulation.view.shots.about().ends")) === 0, "the ways are gone");
  const far = () => b.js(`(() => { const v = simulation.view, a = v.camera.position, r = v.bots[0].group.position; return a.distanceTo(r); })()`);
  const near = await far();
  const turn = (y) => b.js(`document.querySelector(".sim canvas").dispatchEvent(new WheelEvent("wheel", { deltaY: ${y}, bubbles: true, cancelable: true }))`);
  for (let i = 0; i < 6; i++) await turn(120);
  await until(async () => (await far()) > near * 2, "the camera goes away");
  await turn(-150);
  await until(async () => (await far()) < near * 3, "and comes back");
  await again();
  await start();
  const intake = async () => (await sim()).mechanisms.find((m) => m.name === "Intake").speed;
  assert.ok((await intake()) < 10, "it stands");
  await b.press("Auto intake", ".sim .bar");
  // Eight pieces are in the robot, and it has space for more
  await until(async () => (await intake()) > 100, "the intake runs without a key");
  await b.press("Auto intake", ".sim .bar");
  await until(async () => (await intake()) < 60, "and stops");
  await b.js("simulation.view.zooms.follow = 1");
  const frames = await b.js("simulation.view.frames");
  await wait(1000);
  console.log("pictures in a second:", (await b.js("simulation.view.frames")) - frames);
});

test("a gamepad drives, and small movements of a stick do nothing", async () => {
  await again();
  await tab("Controls");
  await b.js(`pad("Xbox 360 Controller (XInput STANDARD GAMEPAD)", [0.05, 0.05, 0.05, 0])`);
  await b.until(`document.querySelector(".sim .panel").textContent.includes("Gamepad: Xbox")`);
  await b.js(`pad("Xbox", [0.05, 0.05, 0, 0], [9])`);
  await until(async () => (await mode()) === "run", "the Menu button starts");
  await b.js(`pad("Xbox", [0.05, 0.05, 0.05, 0])`);
  await wait(500);
  const from = at(await sim());
  assert.ok((await sim()).speed < 0.02, "dead zone");
  await b.js(`pad("Xbox", [0, 1, 0, 0])`);
  await until(async () => from[0] - at(await sim())[0] > 0.6, "the left stick drives");
  await b.js(`pad("DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c)", [0, 0, 0, 0], [6])`);
  await b.until(`[...document.querySelectorAll(".sim table.keys td")].some((x) => x.textContent === "L2")`);
  await until(async () => (await sim()).mechanisms.find((m) => m.name === "Intake").speed > 100, "the trigger runs the intake");
  await b.js("pads = []");
});

test("buttons can be changed, and stay changed", async () => {
  await b.press("Shoot: Change", ".sim");
  await b.key("k", { code: "KeyK" });
  await b.press("Take pieces: Change", ".sim");
  await b.js(`pad("Xbox", undefined, [10])`);
  await b.until(`!document.querySelector(".sim .busyText")`);
  await b.js("pads = []");
  await b.press("Turn left: Change", ".sim");
  await b.key("Escape", { code: "Escape" });
  await b.fill(`css:[aria-label="Dead zone of the sticks"]`, "20", ".sim");
  await b.fill(`css:[aria-label="Slow speed"]`, "50", ".sim");
  await b.press("Directions of the field", ".sim");
  const kept = await b.js(`JSON.parse(localStorage.getItem("simulation-controls"))`);
  assert.deepEqual([kept.bindings.shoot, kept.bindings.intake, kept.bindings.ccw.key, kept.dead, kept.slow, kept.relative],
    [{ key: "KeyK", pad: 7 }, { key: "KeyR", pad: 10 }, "KeyQ", 0.2, 0.5, false]);
  assert.ok(await b.js(`!!document.querySelector(".sim")`), "Escape only ends the choice");
  await b.press("Use the first settings again", ".sim");
  await b.key("f", { code: "KeyF" });
  await b.until(`(({ bindings, relative }) => bindings.shoot.key === "Space" && relative)(JSON.parse(localStorage.getItem("simulation-controls")))`);
});

test("each camera shows the robot", async () => {
  const eye = () => b.js("simulation.view.camera.position.toArray()");
  await b.press("From above", ".sim .bar");
  await until(async () => (await eye())[2] > 8, "the view from above");
  await shot("32-from-above");
  await b.press("Driver station", ".sim .bar");
  await until(async () => (await eye())[0] < 0.1 && (await eye())[2] < 2.2, "the eyes of a driver");
  await shot("33-driver-station");
  await b.press("Free", ".sim .bar");
  await wait(300);
  const old = await eye();
  await b.drag([800, 500], [950, 520]);
  assert.ok(Math.hypot(...(await eye()).map((v, i) => v - old[i])) > 0.3, "the mouse turns the free view");
  await b.key("x", { code: "KeyX" });
  await b.until(`document.querySelector('.sim .bar [aria-pressed="true"]').textContent === "Follow"`);
  const robot = at(await sim());
  await until(async () => Math.hypot((await eye())[0] - robot[0], (await eye())[1] - robot[1]) < 5, "it follows the robot");
});

test("pause, slow motion and start again", async () => {
  if ((await mode()) !== "run") await b.press("Continue", ".sim .bar");
  await b.press("Pause", ".sim .bar");
  await wait(150);
  const t = (await sim()).t;
  await wait(400);
  assert.equal((await sim()).t, t);
  await option("Speed of time", "0.1");
  await b.key("p", { code: "KeyP" });
  await wait(1500);
  const slow = (await sim()).t - t;
  assert.ok(slow > 0.05 && slow < 0.35, `${slow} s in 1.5 s`);
  await option("Speed of time", "1");
  await b.key("Backspace", { code: "Backspace" });
  await until(async () => (await mode()) === "ready", "a new start");
});

test("a match has a clock with periods, another robot and the red side", async () => {
  await tab("Match");
  await option("Time", "match");
  await option("Alliance", "red");
  await option("Start place", "2");
  await option("Other robot", "push");
  await until(async () => (await mode()) === "ready", "a new start");
  await wait(500);
  await start();
  await until(async () => (await sim()).robots.length === 2 && at(await sim())[0] > 9, "two robots, own at the red side");
  await b.until(`document.querySelector(".sim .score").textContent.includes("Autonomous")`);
  assert.match(await b.js(`document.querySelector(".sim .phases [aria-current]").textContent`), /Autonomous/);
  const [mine, other] = (await sim()).robots.map((r) => r.at);
  await b.key("s", { code: "KeyS", hold: 500 });
  assert.ok(Math.hypot(at(await sim())[0] - mine[0], at(await sim())[1] - mine[1]) < 0.1, "nobody drives in the autonomous period");
  await until(async () => (await sim()).phase.name === "Transition", "the next period", 40000);
  await until(async () => Math.hypot((await sim()).robots[1].at[0] - other[0], (await sim()).robots[1].at[1] - other[1]) > 1, "the other robot comes");
  await shot("34-opponent");
  await option("Other robot", "still");
  await option("Other robot", "none");
  await option("Alliance", "blue");
  await option("Time", "free");
  await option("Field", "practice");
  await b.until(`!document.querySelector(".sim .phases")`);
  await wait(400);
  await shot("35-practice-field");
  await option("Field", "rebuilt-2026");
  await b.until(`document.querySelector(".sim .phases")`);
});

test("the panel of the robot changes the project", async () => {
  await tab("Robot");
  await b.until(`document.querySelectorAll(".sim .can li").length >= 8`);
  const field = async (label, text, key, value) => {
    await b.fill(`css:[aria-label="${label}"]`, text, ".sim");
    await until(async () => JSON.stringify((await drivetrain()).sim?.[key]) === JSON.stringify(value), `${key} ${value}, now ${JSON.stringify((await drivetrain()).sim)}`);
    await b.until(`!document.querySelector(".sim [role=alert]")`);
  };
  await field("Pieces in the robot", "20", "capacity", 20);
  await field("Width", "400", "intake_width_mm", 400);
  await field("Outside the bumpers", "200", "intake_reach_mm", 200);
  await field("Pieces each second", "5", "intake_rate", 5);
  await field("Exit Z", "550", "exit_mm", [0, 0, 550]);
  await field("Direction on the robot", "180", "shot_yaw_deg", 180);
  await field("Wheel diameter", "100", "shooter_wheel_mm", 100);
  await field("Shots each second", "4", "shot_rate", 4);
  await field("Hook Z", "600", "hook_mm", [(await b.js(`+document.querySelector('.sim [aria-label="Hook X"]').value`)), 600]);
  await option("Side", "back");
  await until(async () => (await drivetrain()).sim.intake_side === "back", "the side");
  await option("The piece goes", "1");
  await until(async () => (await drivetrain()).sim.transfer === 1 && (await drivetrain()).sim.intake_side === "back", "both choices");
  const lift = (await mechanisms()).find((m) => m.type === "elevator");
  await field("Pieces in the robot", "12", "capacity", 12);
  await b.fill(`css:[aria-label="${lift.name}: Position 2"]`, "300", ".sim");
  await until(async () => Math.abs((await mechanisms()).find((m) => m.id === lift.id).sim?.positions?.[1] - 0.3) < 1e-9, "a position");
  await wait(500);
  await shot("36-robot-panel");
  await again();
  await start();
  const heights = () => b.js("simulation.view.heights()");
  const low = await heights();
  await b.key("2", { code: "Digit2", hold: 100 });
  await until(async () => Math.abs((await sim()).mechanisms.find((m) => m.id === lift.id).shown - 300) < 5, "button 2 moves the elevator to 300 mm");
  await until(async () => (await heights()).some((h, i) => Math.abs(h - low[i] - 300) < 6), "the carriage in the picture is 300 mm higher");
  await shot("37-elevator-up");
  await option(`${lift.name}: Task`, "climber");
  await until(async () => (await mechanisms()).find((m) => m.id === lift.id).sim.role === "climber", "a new task");
  await b.press("Swerve", ".sim");
  await until(async () => (await drivetrain()).sim.tank === true, "a tank drive");
  await b.until(`document.querySelector(".sim .can").textContent.includes("tank drive")`);
  await b.press("Swerve", ".sim");
  await b.js(`[...document.querySelectorAll(".sim label")].find((x) => x.textContent.startsWith("Mass and centre")).click()`);
  await until(async () => (await drivetrain()).sim.drawn_mass === true, "the drawn mass");
  await b.press("Lend the mechanisms that are missing", ".sim");
  await b.until(`!document.querySelector(".sim .panel").textContent.includes("lent by")`);
  await b.press("Lend the mechanisms that are missing", ".sim");
  await b.until(`document.querySelector(".sim .panel").textContent.includes("lent by")`);
  // All changes are commands of the project
  for (let i = 0; i < 40 && (await drivetrain()).sim; i++) await s.call("undo");
  assert.equal((await drivetrain()).sim, undefined);
  await b.js("location.reload()");
  await wait(300);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.press("css:.play", ".top");
  await b.until(`document.querySelector(".sim .hud")`);
  await fake();
});

test("points on the field make a way that the robot drives alone", async () => {
  await tab("Autonomous");
  await b.press("From above", ".sim .panel");
  await wait(900);
  const [x0, y0] = at(await sim() ?? (await s.call("sim_start", {})).state);
  for (const [x, y] of [[x0 - 1, y0], [x0 - 1.5, y0 - 1]]) {
    const n = (await drivetrain()).sim?.auto?.length ?? 0;
    await b.click(...(await b.js(`simulation.view.onScreen(${x}, ${y})`)));
    await until(async () => (await drivetrain()).sim?.auto?.length === n + 1, `point ${n + 1}`);
    await wait(500);
  }
  const auto = async () => (await drivetrain()).sim.auto;
  assert.ok(Math.abs((await auto())[0].x - x0 + 1) < 0.03, JSON.stringify(await auto()));
  await b.fill(`css:[aria-label="Y 2"]`, String(Math.round((y0 - 0.9) * 100) / 100), ".sim");
  await b.fill(`css:[aria-label="Direction 2"]`, "90", ".sim");
  await until(async () => (await auto())[1].yaw === 90, "a direction");
  await option("Action 2", "shoot");
  await until(async () => (await auto())[1].act === "shoot", "an action");
  assert.equal((await auto())[1].yaw, 90, "the direction stays");
  await b.press("Also in free practice", ".sim");
  await until(() => b.js("simulation.view.path.children.length === 3"), "a line and two numbers on the field");
  await wait(600);
  await shot("38-way");
  await start();
  await until(async () => (await sim()).way >= 1, "the first point");
  await until(async () => (await sim()).way === 2, "the second point and its shots", 25000);
  const [x, y] = at(await sim());
  assert.ok(Math.hypot(x - (x0 - 1.5), y - (y0 - 0.9)) < 0.4, `${x} ${y}`);
  await again();
  await b.press("Delete 1", ".sim");
  await until(async () => (await auto()).length === 1, "one point less");
  await b.press("Delete all points", ".sim");
  await until(async () => (await auto()).length === 0, "no points");
  await b.press("Also in free practice", ".sim");
});

test("graphs, the recording and the exported files", async () => {
  await again();
  await wait(300);
  await start();
  await b.key("w", { code: "KeyW", hold: 700 });
  await until(async () => (await sim()).t > 1.2, "some time");
  assert.ok((await s.call("sim_series", { points: 100 })).series.lines[4].some((v) => +v > 1), "the speed is recorded");
  await b.press("Pause", ".sim .bar");
  await tab("Graphs");
  await b.until(`document.querySelectorAll(".sim .chart polyline").length >= 6`);
  await shot("39-graphs");
  const now = await b.js("simulation.view.onScreen && document.querySelector('.sim .timeline input').value");
  await b.click(...(await b.find("css:.chart svg", ".sim")));
  await b.until(`+document.querySelector(".sim .timeline input").value < ${now} - 0.3`);
  await b.press("Play the recording", ".sim");
  await b.until(`+document.querySelector(".sim .timeline input").value >= ${now} - 0.1`);
  await b.js(`(() => { const e = document.querySelector(".sim .timeline input"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, 0.2); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await b.until(`Math.abs(+document.querySelector(".sim .timeline input").value - 0.2) < 0.05`);
  for (const [name, file, start] of [["Save as CSV", "run.csv", "Time (s)"], ["Save for AdvantageScope", "run.wpilog", "WPILOG"]]) {
    b.answer(join(out, file));
    await b.press(name, ".sim");
    await until(() => { try { return readFileSync(join(out, file), "latin1").startsWith(start); } catch { return false; } }, file);
  }
  await b.press("Continue", ".sim .bar");
  await until(async () => (await sim()).t > now, "it goes on from the end");
});

test("the controls on the screen drive too", async () => {
  await again();
  await tab("Controls");
  await b.press("Controls on the screen", ".sim");
  await start();
  const from = at(await sim());
  const [x, y] = await b.find(`css:.touch [aria-label="Drive"]`, ".sim");
  await b.mouse("mousePressed", x, y);
  await b.mouse("mouseMoved", x, y + 40);
  await until(async () => from[0] - at(await sim())[0] > 0.5, "the pad drives back");
  await b.mouse("mouseReleased", x, y + 40);
  const press = await b.find("Take pieces", ".touch");
  await b.mouse("mousePressed", ...press);
  await until(async () => (await sim()).mechanisms.find((m) => m.name === "Intake").speed > 100, "the intake");
  await shot("40-screen-controls");
  await b.mouse("mouseReleased", ...press);
  await b.press("Controls on the screen", ".sim");
  await b.until(`!document.querySelector(".touch")`);
});

test("a robot program drives the robot over the protocol of WPILib", async () => {
  const p = await program();
  await tab("Program");
  await b.fill(`css:[aria-label="Address"]`, p.address, ".sim");
  await b.press("Connect", ".sim");
  await b.until(`document.querySelectorAll(".sim table.map tbody tr").length >= 9`);
  const from = at(await sim());
  // The program drives with the left stick and measures the way with its encoder
  await b.js(`pad("Xbox", [0, 1, 0, 0])`);
  await until(async () => from[0] - at(await sim())[0] > 0.5, "the program drives");
  await until(() => p.seen.count < -4096 && p.seen.enabled && p.seen.volts > 6, "the sensors arrive");
  await b.js("pads = []");
  await shot("41-robot-program");
  const link = () => s.call("sim_link");
  await b.press("Front left, drive: Turn the direction around", ".sim");
  await until(async () => (await link()).map.drive[0].motor.invert, "the other direction");
  await b.press("Front left, drive: Sensor ±", ".sim");
  await until(async () => (await link()).map.drive[0].sensor.invert, "the other direction of the sensor");
  await b.fill(`css:[aria-label="Front left, drive: for one turn"]`, "2048", ".sim");
  await until(async () => (await link()).map.drive[0].sensor.per_turn === 2048, "counts for one turn");
  await option("Front left, steering: Motor", "");
  await until(async () => (await link()).map.steer[0].motor === null, "no motor");
  await option("Front left, steering: Sensor", "Encoder/7 >count");
  await until(async () => (await link()).map.steer[0].sensor.device === "Encoder/7", "another sensor");
  await b.press("Guess again", ".sim");
  await until(async () => (await link()).map.steer[0].motor !== null && !(await link()).map.drive[0].motor.invert, "the first guess");
  await b.press("Disconnect", ".sim");
  await b.until(`document.querySelector(".sim .panel [role=status]").textContent.includes("Not connected")`);
  p.close();
});

test("Escape and “Design” go back, and all texts are Turkish in Turkish", async () => {
  await b.js("document.activeElement.blur()");
  await b.key("Escape", { code: "Escape" });
  await b.until(`!document.querySelector(".sim") && document.querySelector(".left")`);
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, language: "tr" } });
  await b.js("location.reload()");
  await wait(300);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.press("css:.play", ".top");
  await b.until(`document.querySelector(".sim .hud")`);
  for (const name of ["Robot", "Kumanda", "Otonom", "Program", "Grafikler", "Maç"]) {
    await b.press(name, ".sim .tabs");
    await wait(150);
  }
  assert.deepEqual(await b.js("[...missing]"), []);
  await shot("42-turkish");
  await b.press("Tasarım", ".top");
  await b.until(`!document.querySelector(".sim")`);
  assert.deepEqual(b.problems, []);
});
