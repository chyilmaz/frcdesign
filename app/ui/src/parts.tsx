/** Small controls that all panels use */
import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { t } from "./i18n";
import { useStore } from "./store";

/** Reads a length or a sum: 25.4*2, 1.5in, (3+4)/2. An inch after a fraction is for all of it: 3/16in */
export function calculate(text: string): number | null {
  const tokens = text.replaceAll(",", ".").match(/\d+\.?\d*|\.\d+|in|"|mm|[-+*/()]|\S/g) ?? [];
  let i = 0;
  /** Unit of the last number, in mm */
  let unit = 0;
  const atom = (): number => {
    const x = tokens[i++];
    let value: number;
    if (x === "-") return -atom();
    if (x === "(") {
      value = sum();
      if (tokens[i++] !== ")") throw 0;
    } else unit = 0, value = x !== undefined && /^[\d.]/.test(x) ? parseFloat(x) : NaN;
    if (tokens[i] === "in" || tokens[i] === '"') [i, value, unit] = [i + 1, value * 25.4, 25.4];
    else if (tokens[i] === "mm") [i, unit] = [i + 1, 1];
    return value;
  };
  const product = (): number => {
    let v = atom();
    let plain = !unit;
    while (tokens[i] === "*" || tokens[i] === "/") {
      const times = tokens[i++] === "*";
      const next = atom();
      v = times ? v * next : (v / next) * (plain && unit ? unit * unit : 1);
      plain &&= !unit;
    }
    return v;
  };
  const sum = (): number => {
    let v = product();
    while (tokens[i] === "+" || tokens[i] === "-") v = tokens[i++] === "+" ? v + product() : v - product();
    return v;
  };
  try {
    const v = sum();
    return i === tokens.length && Number.isFinite(v) ? v : null;
  } catch {
    return null;
  }
}

const shown = (v: number) => String(Math.round(v * 1e4) / 1e4);

export function Num({ value, onChange, unit, min, max, whole, empty, label }: {
  value: number | null | undefined; onChange: (v: number | null) => void; unit?: string; min?: number; max?: number; whole?: boolean;
  /** An empty field is allowed and means no value */
  empty?: boolean; label?: string;
}) {
  const inches = useStore((s) => s.settings?.inches) && unit === "mm";
  const [text, setText] = useState<string | null>(null);
  const now = value === null || value === undefined ? "" : shown(value);
  const next = text === null ? null : calculate(text);
  const bad = text !== null && !(empty && text.trim() === "") && (next === null || (min !== undefined && next < min) || (max !== undefined && next > max));
  const commit = () => {
    if (text === null) return;
    if (empty && text.trim() === "") value !== null && value !== undefined && onChange(null);
    else if (!bad && next !== null && next !== value) onChange(whole ? Math.round(next) : next);
    setText(null);
  };
  return (
    <span className={`num${bad ? " bad" : ""}`}>
      <input
        aria-label={label} value={text ?? now} inputMode="decimal" spellCheck={false}
        onChange={(e) => setText(e.target.value)} onFocus={(e) => e.target.select()} onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") commit();
          if (e.key === "Escape") setText(null);
          e.stopPropagation();
        }}
      />
      {unit && <i>{inches && value ? `${(value / 25.4).toFixed(3)} in` : unit}</i>}
    </span>
  );
}

export function Text({ value, onChange, label, area, placeholder, focus, onDone }: {
  value: string; onChange: (v: string) => void; label?: string; area?: boolean; placeholder?: string;
  /** For a field that appears to change a name: it has the focus, and `onDone` comes when the person leaves it */
  focus?: boolean; onDone?: () => void;
}) {
  const [text, setText] = useState(value);
  useEffect(() => setText(value), [value]);
  const commit = () => {
    if (text !== value) onChange(text);
    onDone?.();
  };
  const all = { "aria-label": label, value: text, placeholder, onBlur: commit };
  if (area) return <textarea {...all} rows={4} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />;
  return (
    <input
      {...all} autoFocus={focus} onFocus={(e) => focus && e.target.select()} spellCheck={false} onChange={(e) => setText(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === "Enter") e.currentTarget.blur();
        if (e.key === "Escape") (setText(value), onDone && (e.preventDefault(), onDone()));
        e.stopPropagation();
      }}
    />
  );
}

export function Pick<T extends string>({ value, options, onChange, label }: {
  value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; label?: string;
}) {
  return (
    <select aria-label={label} value={value} onChange={(e) => onChange(e.target.value as T)}>
      {options.map(([v, name]) => (
        <option key={v} value={v}>{name}</option>
      ))}
    </select>
  );
}

export const Row = ({ name, children }: { name: string; children: ReactNode }) => (
  <label className="row">
    <span>{name}</span>
    <span className="field">{children}</span>
  </label>
);

export const Check = ({ value, onChange, children }: { value: boolean; onChange: (v: boolean) => void; children: ReactNode }) => (
  <label className="check">
    <input type="checkbox" checked={value} onChange={(e) => onChange(e.target.checked)} />
    <span>{children}</span>
  </label>
);

export function Dialog({ title, onClose, children, actions, wide, big }: {
  title: string; onClose: () => void; children: ReactNode; actions?: ReactNode; wide?: boolean | "settings" | "make"; big?: boolean;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  // Before the first picture, so the page never shows it in its place in the text
  useLayoutEffect(() => ref.current?.showModal(), []);
  // A click counts as outside only if it also began there: the content can move under the pointer
  const outside = useRef(false);
  return (
    <dialog
      ref={ref} className={big ? "big" : wide === true ? "wide" : wide || ""} aria-label={title} onCancel={(e) => (e.preventDefault(), onClose())}
      onKeyDown={(e) => e.stopPropagation()} onMouseDown={(e) => (outside.current = e.target === ref.current)}
      onClick={(e) => e.target === ref.current && outside.current && onClose()}
    >
      <header>
        <h2>{title}</h2>
        <button className="icon" onClick={onClose} aria-label={t("Close")}><Icon name="x" /></button>
      </header>
      <div className="body">{children}</div>
      {actions && <footer>{actions}</footer>}
    </dialog>
  );
}

const PATHS: Record<string, string> = {
  more: "M5 11a1 1 0 100 2 1 1 0 000-2zM12 11a1 1 0 100 2 1 1 0 000-2zM19 11a1 1 0 100 2 1 1 0 000-2z", lighten: "M3 5h18v14H3zM7 15l3.500-6 3.500 6zM14.500 9H18l-1.700 3z",
  bulb: "M9 18h6M10 21h4M12 3a6 6 0 00-3.500 10.900c.6.5 1 1.300 1 2.100h5c0-.8.4-1.600 1-2.100A6 6 0 0012 3z", person: "M12 4a4 4 0 100 8 4 4 0 000-8zM4 21c0-4 3.600-6 8-6s8 2 8 6", wand: "M4 20L15 9M17 3v4M15 5h4M20 11v3M18.500 12.500h3M9 4v3M7.500 5.500h3",
  plate: "M3 7l4-3h14v13l-4 3H3zM8 9h.01M16 9h.01M8 15h.01M16 15h.01", shield: "M12 3l8 3v6c0 5-3.500 8-8 9-4.500-1-8-4-8-9V6zM8.500 12l2.500 2.500 4.500-5", calc: "M5 3h14v18H5zM8 6h8v3H8zM8 13h.01M12 13h.01M16 13h.01M8 17h.01M12 17h.01M16 17h.01", pen: "M4 20l1-4L16 5l3 3L8 19z",
  arm: "M5 20h6M8 20v-6M8 12a2 2 0 100-4 2 2 0 000 4zM9.500 8.500L16 5M18 6.500a2 2 0 100-4 2 2 0 000 4zM19 6l1 4", plug: "M9 3v5M15 3v5M6 8h12v4a6 6 0 01-12 0zM12 18v3", side: "M3 4h18v16H3zM9 4v16", info: "M12 3a9 9 0 100 18 9 9 0 000-18zM12 11v5M12 8h.01",
  check: "M4 12l5 5L20 6", folder: "M3 6h7l2 2h9v11H3z", flat: "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8", cut: "M4 5h16v14H4zM12 2v20M15 9l2 0M15 13l2 0", swap: "M4 8h14l-4-4M20 16H6l4 4",
  solid: "M12 3l8 4.500v9L12 21l-8-4.500v-9zM5 8l7 4 7-4M12 12v8M8 10.500v7M16 10.500v7", wires: "M12 3l8 4.500v9L12 21l-8-4.500v-9zM12 3v9M12 12l8 4.500M12 12l-8 4.500",
  clear: "M9 4h11v11H9zM4 9h11v11H4z", keys: "M3 6h18v12H3zM7 10h.01M11 10h.01M15 10h.01M8 14h8",
  x: "M6 6l12 12M18 6L6 18", plus: "M12 5v14M5 12h14", undo: "M9 14L4 9l5-5M4 9h10a6 6 0 010 12h-3", redo: "M15 14l5-5-5-5M20 9H10a6 6 0 000 12h3",
  select: "M5 3l14 8-6 2-3 6z", move: "M12 3v18M3 12h18M12 3l-3 3M12 3l3 3M12 21l-3-3M12 21l3-3M3 12l3-3M3 12l3 3M21 12l-3-3M21 12l-3 3",
  rotate: "M20 12a8 8 0 11-2.5-5.8M20 3v5h-5", mate: "M3 8h8v8H3zM13 8h8v8h-8zM11 12h2", measure: "M3 16L16 3l5 5L8 21zM7 12l2 2M10 9l2 2M13 6l2 2",
  fit: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5", eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12zM12 9a3 3 0 100 6 3 3 0 000-6z",
  off: "M4 4l16 16M9.5 5.4A10 10 0 0112 5c6 0 10 7 10 7a17 17 0 01-3 3.600M6 7.500A17 17 0 002 12s4 7 10 7a10 10 0 004-.8",
  cube: "M12 3l8 4.500v9L12 21l-8-4.500v-9zM12 12l8-4.500M12 12v9M12 12L4 7.500", group: "M3 7h7l2 2h9v10H3z", bolt: "M13 2L5 14h6l-1 8 9-13h-7z",
  gear: "M12 9a3 3 0 100 6 3 3 0 000-6zM12 2v3M12 19v3M2 12h3M19 12h3M5 5l2 2M17 17l2 2M19 5l-2 2M7 17l-2 2", save: "M5 3h11l3 3v15H5zM8 3v6h7V3M8 21v-7h8v7",
  open: "M3 6h7l2 2h9v3M3 6v13h16l3-8H7l-4 8", send: "M4 12l16-8-6 16-3-7z", stop: "M7 7h10v10H7z", play: "M7 4l13 8-13 8z", car: "M4 14l2-6h12l2 6v4H4zM7 18v2M17 18v2",
  sound: "M4 9v6h4l5 4V5L8 9zM16 9a4 4 0 010 6M18.5 6.5a8 8 0 010 11", mute: "M4 9v6h4l5 4V5L8 9zM16 9.5l5 5M21 9.5l-5 5",
  up: "M6 15l6-6 6 6", down: "M6 9l6 6 6-6", right: "M9 6l6 6-6 6", back: "M15 6l-6 6 6 6", trash: "M4 7h16M9 7V4h6v3M6 7l1 14h10l1-14", copy: "M8 8h12v12H8zM16 8V4H4v12h4",
  magnet: "M6 3v9a6 6 0 0012 0V3h-4v9a2 2 0 01-4 0V3zM6 7h4M14 7h4",
  extrude: "M4 15l8 4 8-4-8-4zM12 14V3M9 6l3-3 3 3", hole: "M4 5h16v14H4zM12 8a4 4 0 100 8 4 4 0 000-8z", box: "M4 8l8-4 8 4v8l-8 4-8-4zM4 8l8 4 8-4M12 12v8", cylinder: "M5 6a7 3 0 1014 0 7 3 0 10-14 0v12a7 3 0 0014 0V6",
  tube: "M5 5h14v14H5zM8.500 8.500h7v7h-7z", revolve: "M12 3v18M15 6h4v12h-4M9 5c-6 2-7 9-2 12M7 13.500V17H3.500", fillet: "M5 20V12a7 7 0 017-7h8M5 5h.01", chamfer: "M5 20v-7l8-8h7M5 5h.01",
  linear_pattern: "M3 9h5v6H3zM10 9h5v6h-5zM17 9h4v6h-4z", circular_pattern: "M12 3a2 2 0 100 4 2 2 0 000-4zM5 14a2 2 0 100 4 2 2 0 000-4zM19 14a2 2 0 100 4 2 2 0 000-4zM16 6a7 7 0 013 5M8 6a7 7 0 00-3 5M9 18.500a7 7 0 006 0", mirror: "M12 3v18M9 7v10H3zM15 7v10h6z",
  sprocket: "M12 6a6 6 0 100 12 6 6 0 000-12zM12 10a2 2 0 100 4 2 2 0 000-4zM12 3v3M12 18v3M3 12h3M18 12h3M5.600 5.600l2.200 2.200M16.200 16.200l2.200 2.200M18.400 5.600l-2.200 2.200M7.800 16.200l-2.200 2.200", hex_shaft: "M12 3l8 4.500v9L12 21l-8-4.500v-9z",
  sketch: "M4 20l1-4L16 5l3 3L8 19zM4 20h16", out: "M12 15V3M8 7l4-4 4 4M4 14v7h16v-7", cable: "M3 7c6 0 6 10 12 10h6M3 17c6 0 6-10 12-10h6", search: "M11 4a7 7 0 100 14 7 7 0 000-14zM16 16l5 5", dot: "M12 10a2 2 0 100 4 2 2 0 000-4z",
};

export const Icon = ({ name, size = 16 }: { name: string; size?: number }) => (
  <svg className="icon" viewBox="0 0 24 24" width={size} height={size} aria-hidden>
    <path d={PATHS[name]} />
  </svg>
);
