/** Levels of the picture of the simulation. The automatic one starts high and goes down when the computer is too slow. */
import type { SimLook } from "../types";

export type Level = "low" | "medium" | "high";
export type Quality = { shadows: number; reflections: boolean; corners: number; resolution: number; pieces: boolean };

export const LEVELS: Record<Level, Quality> = {
  low: { shadows: 0, reflections: false, corners: 0, resolution: 1, pieces: false },
  medium: { shadows: 2048, reflections: true, corners: 0, resolution: 1.5, pieces: true },
  high: { shadows: 4096, reflections: true, corners: 16, resolution: 2, pieces: true },
};

export const chosen = (look: SimLook, automatic: Level): Quality =>
  look.level === "own" ? { shadows: look.shadows ? 4096 : 0, reflections: look.reflections, corners: look.corners ? 16 : 0, resolution: look.resolution, pieces: look.pieces } : LEVELS[look.level || automatic];

/** Decides from the times between pictures; a hidden window and single slow pictures do not count */
export class Pace {
  private times: number[] = [];

  /** The next lower level, or null */
  add(seconds: number, now: Level): Level | null {
    if (seconds <= 0 || seconds > 0.2) return null;
    this.times.push(seconds);
    if (this.times.length < 120) return null;
    const middle = this.times.sort((a, b) => a - b)[60]!;
    this.times = [];
    // 60 pictures each second, with a little room
    return middle < 1 / 55 || now === "low" ? null : now === "high" ? "medium" : "low";
  }

  reset() {
    this.times = [];
  }
}
