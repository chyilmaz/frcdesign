/** Keyboard and gamepad of the simulation. The buttons can be changed; they are kept on this computer. */
import { t } from "./i18n";
import type { SimMechanism, SimRobot } from "./types";

export type Action =
  | "ahead" | "back" | "left" | "right" | "ccw" | "cw" | "slow" | "relative" | "intake" | "reverse" | "aim" | "shoot" | "feed" | "up" | "down" | "p1" | "p2" | "p3" | "spin" | "pause" | "reset" | "camera" | "autointake" | "sound";

/** Key of the keyboard, and the button of a gamepad in the order of the browsers: A B X Y LB RB LT RT Back Start LS RS ↑ ↓ ← → */
export type Binding = { key: string; pad: number | null };

export const ACTIONS: [Action, string, Binding][] = [
  ["ahead", "Drive ahead", { key: "KeyW", pad: null }], ["back", "Drive back", { key: "KeyS", pad: null }], ["left", "Drive to the left", { key: "KeyA", pad: null }],
  ["right", "Drive to the right", { key: "KeyD", pad: null }], ["ccw", "Turn left", { key: "KeyQ", pad: null }], ["cw", "Turn right", { key: "KeyE", pad: null }],
  ["slow", "Slow while held", { key: "ShiftLeft", pad: 5 }], ["relative", "Directions of the field on or off", { key: "KeyF", pad: 8 }], ["aim", "Aim at the goal", { key: "KeyG", pad: 0 }],
  ["shoot", "Shoot", { key: "Space", pad: 7 }], ["intake", "Take pieces", { key: "KeyR", pad: 6 }], ["reverse", "Give pieces back", { key: "KeyT", pad: 2 }],
  ["feed", "Human player gives pieces", { key: "KeyH", pad: 4 }], ["up", "Climber out", { key: "KeyC", pad: 3 }], ["down", "Climber in", { key: "KeyV", pad: 1 }],
  ["p1", "Position 1", { key: "Digit1", pad: 13 }], ["p2", "Position 2", { key: "Digit2", pad: 14 }], ["p3", "Position 3", { key: "Digit3", pad: 12 }],
  ["spin", "Turn other wheels", { key: "KeyB", pad: 15 }], ["pause", "Start or pause", { key: "KeyP", pad: 9 }], ["reset", "Start again", { key: "Backspace", pad: null }],
  ["camera", "Next camera", { key: "KeyX", pad: 11 }],
  ["autointake", "Automatic intake on or off", { key: "KeyI", pad: 10 }], ["sound", "Sound on or off", { key: "KeyM", pad: null }],
];

const XBOX = ["A", "B", "X", "Y", "LB", "RB", "LT", "RT", "View", "Menu", "LS", "RS", "↑", "↓", "←", "→"];
const SONY = ["✕", "○", "□", "△", "L1", "R1", "L2", "R2", "Create", "Options", "L3", "R3", "↑", "↓", "←", "→"];
export const isSony = (id: string) => /dualsense|dualshock|054c|playstation|^wireless controller/i.test(id);
export const padName = (n: number | null, id = "") => (n === null ? "–" : (isSony(id) ? SONY : XBOX)[n] ?? String(n));
export const keyName = (code: string) => (({ Space: t("Space"), ShiftLeft: "⇧", ShiftRight: "⇧", Backspace: "⌫", Enter: "⏎" }) as Record<string, string>)[code] ?? code.replace(/^(Key|Digit|Arrow)/, "");

export type Bindings = Record<Action, Binding>;
export const standard = () => Object.fromEntries(ACTIONS.map(([a, , b]) => [a, { ...b }])) as Bindings;

export type Controls = { bindings: Bindings; dead: number; relative: boolean; slow: number };
const NAME = "simulation-controls";
export function loadControls(): Controls {
  const first = { bindings: standard(), dead: 0.08, relative: true, slow: 0.35 };
  try {
    const old = JSON.parse(localStorage.getItem(NAME) ?? "{}");
    return { ...first, ...old, bindings: { ...first.bindings, ...old.bindings } };
  } catch {
    return first;
  }
}
export function saveControls(c: Controls) {
  try {
    localStorage.setItem(NAME, JSON.stringify(c));
  } catch {
    // only a convenience
  }
}

/** Dead zone of a stick as a circle, so slow diagonals work; behind it the way starts at zero and gets finer */
export function stick(x: number, y: number, dead: number): [number, number] {
  const r = Math.hypot(x, y);
  if (!(r > dead)) return [0, 0];
  const out = Math.min(1, (r - dead) / (1 - dead));
  return [(x / r) * out ** 1.5, (y / r) * out ** 1.5];
}

export type SimInput = { forward: number; left: number; turn: number; field_relative: boolean; intake: number; shoot: boolean; aim: boolean; feed: boolean; orders: Record<string, object> };
/** For a robot program: axes and buttons as a browser gives them */
export type Pad = { axes: number[]; buttons: boolean[]; pov: number };

/** Positions that the buttons 1, 2 and 3 mean: chosen in the drawing, or the two ends and the middle */
export const positions = (m: SimMechanism, chosen?: number[]): number[] => (chosen?.length === 3 ? chosen : [m.from, (m.from + m.to) / 2, m.to]);

export class Hands {
  keys = new Set<string>();
  /** Keys that were pressed since the last picture; a short press can end before it */
  private tapped = new Set<string>();
  /** From the buttons on the screen */
  touch: { axes: number[]; actions: Set<Action> } = { axes: [0, 0, 0], actions: new Set() };
  /** Something that the person pressed just now */
  onPress: (a: Action) => void = () => {};
  /** While a new button is chosen */
  listen: ((b: Partial<Binding>) => void) | null = null;
  gamepad: string | null = null;
  /** The intake runs without a button, until the robot is full */
  collects = false;
  full = false;
  private orders: Record<string, object> = {};
  private was = new Set<Action>();
  private held = new Set<number>();

  constructor(public controls: Controls) {
    addEventListener("keydown", this.key);
    addEventListener("keyup", this.key);
    addEventListener("blur", this.lost);
    document.addEventListener("visibilitychange", this.lost);
  }

  close() {
    removeEventListener("keydown", this.key);
    removeEventListener("keyup", this.key);
    removeEventListener("blur", this.lost);
    document.removeEventListener("visibilitychange", this.lost);
  }

  /** Everything that was held is free: the window that lost the focus does not get the release of a key */
  private lost = () => {
    this.keys.clear();
    this.tapped.clear();
    this.touch.actions.clear();
    this.touch.axes = [0, 0, 0];
  };
  private key = (e: KeyboardEvent) => {
    // A release always counts, wherever the focus is. macOS sends none for the keys that were held together with ⌘.
    if (e.type === "keyup") return void (e.key === "Meta" ? this.lost() : this.keys.delete(e.code));
    if ((e.target as HTMLElement).closest?.("input:not([type=checkbox], [type=range]), textarea, select, dialog") || e.metaKey || e.ctrlKey) return;
    if (this.listen) return (e.preventDefault(), e.stopImmediatePropagation(), this.listen(e.code === "Escape" ? {} : { key: e.code }));
    // The arrows always drive, and Enter never presses a button that has the focus while driving
    const known = /^Arrow/.test(e.code) || Object.values(this.controls.bindings).some((b) => b.key === e.code);
    if (!known) return;
    e.preventDefault();
    this.keys.add(e.code);
    if (!e.repeat) this.tapped.add(e.code);
  };

  private pad(): Gamepad | null {
    const all = navigator.getGamepads?.() ?? [];
    return all.find((g) => g?.connected && g.mapping === "standard") ?? all.find((g) => g?.connected) ?? null;
  }

  /** Forgets positions and all that is held, for a new start */
  reset() {
    this.lost();
    this.was.clear();
    this.orders = {};
  }

  /** Reads everything once for each picture */
  read(robot: SimRobot, chosen: Record<string, number[]>): { input: SimInput; pad: Pad } {
    const { bindings, dead, slow, relative } = this.controls;
    const g = this.pad();
    this.gamepad = g?.id ?? null;
    const down = new Set<number>();
    g?.buttons.forEach((b, i) => (b.pressed || b.value > 0.3) && down.add(i));
    if (this.listen) {
      const fresh = [...down].find((b) => !this.held.has(b));
      if (fresh !== undefined) this.listen({ pad: fresh });
    }
    this.held = down;
    const now = new Set<Action>();
    for (const [a, b] of Object.entries(bindings) as [Action, Binding][]) if (this.keys.has(b.key) || this.tapped.has(b.key) || (b.pad !== null && down.has(b.pad)) || this.touch.actions.has(a)) now.add(a);
    this.tapped.clear();
    if (!this.listen) for (const a of now) if (!this.was.has(a)) this.onPress(a);
    const fresh = (a: Action) => now.has(a) && !this.was.has(a);
    const on = (a: Action, ...codes: string[]) => +(now.has(a) || codes.some((c) => this.keys.has(c)));
    const [lx, ly] = stick(g?.axes[0] ?? 0, g?.axes[1] ?? 0, dead);
    const [rx] = stick(g?.axes[2] ?? 0, 0, dead);
    const limit = (v: number) => Math.max(-1, Math.min(1, v));
    const k = now.has("slow") ? slow : 1;
    const forward = limit(on("ahead", "ArrowUp") - on("back", "ArrowDown") - ly + this.touch.axes[1]!) * k;
    const left = limit(on("left") - on("right") - lx - this.touch.axes[0]!) * k;
    // Turning at full speed makes a robot hard to drive
    const turn = limit(on("ccw", "ArrowLeft") - on("cw", "ArrowRight") - rx - this.touch.axes[2]!) * 0.7 * k;
    for (const m of robot.mechanisms) {
      if (m.role === "climber") {
        if (fresh("up")) this.orders[m.id] = { goto: m.to };
        if (fresh("down")) this.orders[m.id] = { goto: m.from };
      } else if (m.role === "position") {
        (["p1", "p2", "p3"] as const).forEach((a, i) => fresh(a) && (this.orders[m.id] = { goto: positions(m, chosen[m.id])[i] }));
      } else if (m.role === "spin") {
        this.orders[m.id] = { speed: now.has("spin") ? m.speed : 0 };
      }
    }
    this.was = now;
    const pressed = (i: number) => down.has(i) || (Object.keys(bindings) as Action[]).some((a) => bindings[a].pad === i && now.has(a));
    const buttons = Array.from({ length: 17 }, (_, i) => pressed(i));
    const [dx, dy] = [+buttons[15]! - +buttons[14]!, +buttons[13]! - +buttons[12]!];
    const pov = dx || dy ? (Math.round(Math.atan2(dx, -dy) / (Math.PI / 4)) * 45 + 360) % 360 : -1;
    const hand = +now.has("intake") - +now.has("reverse");
    const intake = hand || now.has("reverse") || now.has("shoot") ? hand : +(this.collects && !this.full);
    return {
      input: { forward, left, turn, field_relative: relative, intake, shoot: now.has("shoot"), aim: now.has("aim"), feed: now.has("feed"), orders: this.orders },
      pad: { axes: [-left, -forward, -turn / 0.7, g?.axes[3] ?? 0, +pressed(6), +pressed(7)], buttons, pov },
    };
  }
}
