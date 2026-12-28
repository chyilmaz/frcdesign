import { invoke } from "@tauri-apps/api/core";
import { Box3, Matrix4, Vector3 } from "three";
import { leaves, request, split, type Mesh, type Model } from "./model";
import type { View } from "./view";

export interface Measurement {
  launched: number | null;
  seconds: number;
}

interface Expected {
  path: string[];
  product: string;
  center: [number, number, number];
  volume: number;
}

/** False while the system does not show the window, for example behind the lock screen. Then there are no frames. */
let onScreen = true;
const frame = () =>
  new Promise<number>((next) => {
    if (onScreen) return requestAnimationFrame(next);
    const { port1, port2 } = new MessageChannel(); // the system slows timers down
    port1.onmessage = () => (port1.close(), next(performance.now()));
    port2.postMessage(null);
  });
const checkScreen = () =>
  new Promise<boolean>((next) => {
    requestAnimationFrame(() => next(true));
    setTimeout(() => next(false), 2000);
  });
const round = (v: number, digits = 2) => Number(v.toFixed(digits));

function numbers(values: number[]) {
  const s = [...values].sort((a, b) => a - b);
  const at = (q: number) => round(s[Math.min(s.length - 1, Math.floor(q * s.length))]!);
  return { n: s.length, median: at(0.5), p95: at(0.95), p99: at(0.99), max: at(1) };
}

/** Waits for the graphics processor and returns the number of pixels that differ from the background */
function visiblePixels(view: View): number {
  view.draw();
  const gl = view.renderer.getContext();
  const { drawingBufferWidth: w, drawingBufferHeight: h } = gl;
  const p = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, p);
  let n = 0;
  for (let i = 4; i < p.length; i += 4) if (p[i] !== p[0] || p[i + 1] !== p[1] || p[i + 2] !== p[2]) n++;
  return n;
}

/** Volume from the triangles, as a test of the transferred mesh */
function meshVolume(m: Mesh): number {
  const corner = (i: number) => new Vector3().fromArray(m.positions, m.indices[i]! * 3);
  let six = 0;
  for (let i = 0; i < m.indices.length; i += 3) six += corner(i).dot(corner(i + 1).cross(corner(i + 2)));
  return six / 6;
}

/** Compares what the viewport draws with the fixture file */
function compare(view: View, model: Model, expected: Expected[]) {
  const all = leaves(model.root);
  const byPath = new Map(all.map((n) => [JSON.stringify(n.path), n]));
  const boxes = model.parts.map((p) => new Box3().setFromArray(p.positions).getCenter(new Vector3()));
  const volumes = model.parts.map(meshVolume);
  let [wrongPath, distance, volume, exact] = [0, 0, 0, 0];
  for (const e of expected) {
    const node = byPath.get(JSON.stringify(e.path));
    if (!node?.instance || node.product !== e.product) {
      wrongPath++;
      continue;
    }
    const { part, index } = node.instance;
    const drawn = new Matrix4();
    view.meshes[part]!.getMatrixAt(index, drawn); // the matrix that goes to the graphics processor
    distance = Math.max(distance, boxes[part]!.clone().applyMatrix4(drawn).distanceTo(new Vector3(...e.center)));
    volume = Math.max(volume, Math.abs(volumes[part]! / e.volume - 1));
    exact = Math.max(exact, Math.abs(model.parts[part]!.volume / e.volume - 1));
  }
  const ok = wrongPath === 0 && all.length === expected.length && byPath.size === all.length && distance < 0.01 && volume < 0.02 && exact < 1e-6;
  return {
    ok, instances: all.length, expected: expected.length, wrong_path: wrongPath, max_distance_mm: distance,
    max_mesh_volume_error: volume, max_exact_volume_error: exact,
  };
}

const pointer = (view: View, type: string, x: number, y: number, button: number, buttons: number) => {
  const kind = type === "click" ? MouseEvent : PointerEvent;
  view.renderer.domElement.dispatchEvent(
    new kind(type, { clientX: x, clientY: y, button, buttons, bubbles: true, cancelable: true, pointerId: 1, pointerType: "mouse" } as PointerEventInit),
  );
};

/** Clicks one plate in each station from above and compares the selection in the tree and in the status line */
async function clicks(view: View, model: Model) {
  const times: number[] = [];
  const wrong: unknown[] = [];
  const r = view.renderer.domElement.getBoundingClientRect();
  for (const station of model.root.children) {
    const plate = station.children.find((c) => c.name === "Plate upper")!;
    const target = new Vector3(5, 5, 6).applyMatrix4(plate.world); // a corner of the plate without holes
    view.controls.target.copy(target).add(new Vector3(30, 20, 0));
    view.camera.position.copy(view.controls.target).add(new Vector3(0, -1, 600));
    view.controls.update();
    await frame();
    view.camera.updateMatrixWorld();
    const p = target.clone().project(view.camera);
    const [x, y] = [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height];
    const t = performance.now();
    pointer(view, "pointerdown", x, y, 0, 1);
    pointer(view, "pointerup", x, y, 0, 0);
    pointer(view, "click", x, y, 0, 0);
    await frame();
    await frame(); // the changed picture is on the way to the screen
    times.push(performance.now() - t);
    const row = document.querySelector<HTMLElement>(".row.selected")?.dataset.path;
    const text = document.getElementById("selection")?.textContent ?? "";
    if (row !== plate.path.join("/") || !text.startsWith(plate.path.join(" / "))) wrong.push({ wanted: plate.path, row, text, picked: view.pick(x, y)?.path });
  }
  return { ok: wrong.length === 0, n: model.root.children.length, wrong, ms: onScreen ? numbers(times) : null };
}

/** Orbit, zoom and pan with mouse events, and a selection each second. One event before each frame. */
async function interaction(view: View, seconds: number) {
  const canvas = view.renderer.domElement;
  const r = canvas.getBoundingClientRect();
  const [cx, cy] = [r.left + r.width / 2, r.top + r.height / 2];
  view.fit();
  await frame();
  const [gaps, draws, hidden]: [number[], number[], number[]] = [[], [], []];
  const draw = view.draw.bind(view);
  view.draw = () => {
    const t = performance.now();
    draw();
    draws.push(performance.now() - t);
  };
  const start = performance.now();
  let last = await frame();
  for (let held = -1, selections = 0; performance.now() - start < seconds * 1000; ) {
    const t = (performance.now() - start) / 1000;
    const button = Math.floor(t / 5) % 3 === 2 ? 2 : 0; // 10 s orbit, 5 s pan
    const [x, y] = [cx + 300 * Math.sin(t * 1.3), cy + 120 * Math.sin(t * 0.9)];
    if (held !== button) {
      if (held >= 0) pointer(view, "pointerup", x, y, held, 0);
      pointer(view, "pointerdown", x, y, button, button === 2 ? 2 : 1);
      held = button;
    }
    pointer(view, "pointermove", x, y, -1, button === 2 ? 2 : 1);
    canvas.dispatchEvent(new WheelEvent("wheel", { deltaY: 8 * Math.cos(t * 0.8), clientX: cx, clientY: cy, bubbles: true, cancelable: true }));
    if (t > selections) {
      view.onSelect(view.pick(cx + (selections % 9) * 40 - 160, cy));
      selections++;
    }
    const now = await frame();
    gaps.push(now - last);
    if (document.hidden) hidden.push(now);
    last = now;
  }
  pointer(view, "pointerup", cx, cy, 0, 0);
  view.draw = draw;
  const sorted = [...gaps].sort((a, b) => b - a);
  const slowest = sorted.slice(0, Math.max(1, Math.round(gaps.length / 100)));
  const sum = (v: number[]) => v.reduce((a, b) => a + b, 0);
  return {
    seconds: round(sum(gaps) / 1000), frames: gaps.length, draws: draws.length, hidden_frames: hidden.length,
    fps_average: round((gaps.length * 1000) / sum(gaps), 1),
    fps_1_percent_low: round((slowest.length * 1000) / sum(slowest), 1),
    frame_ms: numbers(gaps), draw_call_ms: numbers(draws), over_33_ms: gaps.filter((g) => g > 33.4).length,
  };
}

/** The true frame rate on the screen: draw every frame with only light work, no synthetic input events. */
async function screenRate(view: View, seconds = 2) {
  view.fit();
  const axis = new Vector3(0, 0, 1);
  const gaps: number[] = [];
  let last = await frame();
  const end = performance.now() + seconds * 1000;
  while (performance.now() < end) {
    view.camera.position.applyAxisAngle(axis, 0.01);
    view.controls.update();
    view.draw();
    const now = await frame();
    gaps.push(now - last);
    last = now;
  }
  const total = gaps.reduce((a, b) => a + b, 0);
  return { seconds: round(total / 1000), frames: gaps.length, fps: round((gaps.length * 1000) / total, 1), frame_ms: numbers(gaps) };
}

/** Time for one complete frame without waiting for the screen */
function unlimited(view: View, frames = 300) {
  const gl = view.renderer.getContext();
  const pixel = new Uint8Array(4);
  const times: number[] = [];
  view.fit();
  for (let i = 0; i < frames; i++) {
    const t = performance.now();
    view.camera.position.applyAxisAngle(new Vector3(0, 0, 1), 0.02);
    view.controls.update();
    view.draw();
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel); // waits for the graphics processor
    times.push(performance.now() - t);
  }
  const total = times.reduce((a, b) => a + b, 0);
  return { frames, fps: round((frames * 1000) / total, 1), frame_ms: numbers(times) };
}

async function hash(data: ArrayBuffer) {
  const body = data.slice(split(data).body);
  return [...new Uint8Array(await crypto.subtle.digest("SHA-256", body))].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function transfer(op: string, times: number) {
  const [total, core, outside]: [number[], number[], number[]] = [[], [], []];
  let bytes = 0;
  for (let i = 0; i < times; i++) {
    const t = performance.now();
    const data = await request(op);
    const ms = performance.now() - t;
    const { coreMs } = split(data);
    bytes = data.byteLength;
    total.push(ms);
    core.push(coreMs);
    outside.push(ms - coreMs);
  }
  return { bytes, total_ms: numbers(total), core_and_geometry_ms: numbers(core), core_to_window_ms: numbers(outside) };
}

async function crash(load: () => Promise<Model>, view: View) {
  const before = await hash(await request("model"));
  const oldPid = await invoke<number | null>("geometry_pid");
  const reported = await request("crash").then(() => "no error", String);
  const picture = visiblePixels(view) > 0;
  const t = performance.now();
  await load();
  const ms = round(performance.now() - t);
  const [after, pid] = [await hash(await request("model")), await invoke<number | null>("geometry_pid")];
  const ok = reported === "Geometry process: process stopped" && picture && before === after && pid !== null && pid !== oldPid;
  return { ok, reported, picture_stays: picture, same_meshes: before === after, new_process: pid !== oldPid, recovery_ms: ms, mesh_sha256: after };
}

/** Runs all measurements, writes the result and closes the program */
export async function measure(m: Measurement, view: View, load: () => Promise<Model>, windowReady: number) {
  const zero = m.launched === null ? 0 : performance.timeOrigin - m.launched;
  const errors: string[] = [];
  window.addEventListener("error", (e) => errors.push(String(e.message)));
  const result: Record<string, unknown> = { errors };
  try {
    const asked = performance.now();
    const model = await load();
    const received = performance.now();
    view.fit();
    const pixels = visiblePixels(view);
    const done = performance.now();
    onScreen = await checkScreen();
    await frame();
    const shown = performance.now();
    const canvas = view.renderer.domElement;
    const gl = view.renderer.getContext();
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    result.start = {
      page_ms: round(zero), window_ready_ms: round(zero + windowReady), model_ms: round(zero + received),
      first_image_ms: round(zero + done), first_image_on_screen_ms: onScreen ? round(zero + shown) : null,
      open_model_ms: round(done - asked), geometry_ms: round(model.ms.geometry), core_ms: round(model.ms.core), visible_pixels: pixels,
    };
    result.environment = {
      canvas: [canvas.width, canvas.height], pixel_ratio: window.devicePixelRatio, on_screen: onScreen,
      gpu: info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : null, agent: navigator.userAgent,
    };
    result.payload = { bytes: model.bytes, parts: model.parts.length, triangles_sent: model.parts.reduce((n, p) => n + p.triangles, 0),
      triangles_drawn: model.parts.reduce((n, p) => n + p.triangles * p.instances.length, 0), draw_calls: view.renderer.info.render.calls };
    result.scene = compare(view, model, await invoke<Expected[]>("expected"));
    if (m.seconds > 0) {
      canvas.setPointerCapture = () => {}; // made events have no real pointer to capture
      canvas.releasePointerCapture = () => {};
      result.picture = (view.draw(), canvas.toDataURL("image/png"));
      result.screen_rate = onScreen ? await screenRate(view) : null;
      result.clicks = await clicks(view, model);
      result.transfer_model = await transfer("model", 30);
      result.transfer_merged = await transfer("robot-mesh", 10);
      result.crash = await crash(load, view);
      result.unlimited = unlimited(view);
      result.interaction = onScreen ? await interaction(view, m.seconds) : null;
      result.scene_after = compare(view, await load(), await invoke<Expected[]>("expected"));
    }
  } catch (e) {
    errors.push(String(e));
  }
  await invoke("finish", { result });
}
