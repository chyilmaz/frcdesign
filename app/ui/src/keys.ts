/** Keys of the commands. They are written like "mod+shift+z"; mod is the command key on a Mac and Ctrl on other computers. */
import { s } from "./store";

export const KEYS: Record<string, string> = {
  new: "mod+n", open: "mod+o", save: "mod+s", save_as: "mod+shift+s", undo: "mod+z", redo: "mod+shift+z", export: "mod+e", settings: "mod+,", palette: "mod+k",
  copy: "mod+c", paste: "mod+v", duplicate: "mod+d", all: "mod+a", linked: "l", delete: "delete", detach: "u",
  select: "s", move: "m", rotate: "r", mate: "j", measure: "d", turn: "shift+r", tilt: "alt+r",
  fit: "f", fit_all: "shift+f", view0: "1", view1: "2", view2: "3", view3: "4", hide: "h", isolate: "shift+h", show: "alt+h", clear: "x", section: "k", flat: "p", keys: "?",
  group: "mod+g", ungroup: "mod+shift+g", lock: "shift+l", unlock: "alt+l", arrange: "a", mirror: "shift+m", straighten: "shift+s", explode: "e", steps: "shift+e", balance: "b", fold: "n",
};

const mac = navigator.platform.startsWith("Mac");
export const keyOf = (id: string): string => s.settings?.keys[id] ?? KEYS[id] ?? "";

/** The key press as text, or null for a key that is only held */
export function pressed(e: KeyboardEvent): string | null {
  if (["Shift", "Control", "Alt", "Meta", "Dead", "CapsLock", "Tab"].includes(e.key) && !e.code.startsWith("Key")) return null;
  // Alt gives another letter on a Mac
  const key = e.altKey && e.code.startsWith("Key") ? e.code.slice(3).toLowerCase() : e.key === "Backspace" ? "delete" : e.key === " " ? "space" : e.key.toLowerCase();
  const letter = /^[a-zçğıöşü]$/.test(key) || key.length > 1;
  return [(e.metaKey || e.ctrlKey) && "mod", e.altKey && "alt", e.shiftKey && letter && "shift", key].filter(Boolean).join("+");
}

const SIGNS: Record<string, [string, string]> = { mod: ["⌘", "Ctrl"], alt: ["⌥", "Alt"], shift: ["⇧", "Shift"], delete: ["⌫", "Del"] };
export function shown(keys: string): string {
  const parts = keys.split(/\+(?=.)/).map((k) => SIGNS[k]?.[mac ? 0 : 1] ?? (k.length === 1 ? k.toUpperCase() : k[0]?.toUpperCase() + k.slice(1)));
  if (!mac) return parts.join("+");
  return (keys.includes("shift+") ? parts.sort((a, b) => +(b === "⇧") - +(a === "⇧")) : parts).join("");
}
