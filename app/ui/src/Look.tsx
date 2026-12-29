/** The cube and the buttons for the picture, and the bar of the section view */
import { useEffect, useRef, useState } from "react";
import { commands } from "./commands";
import { t } from "./i18n";
import { Icon } from "./parts";
import { look, set, useStore, viewport } from "./store";
import type { Look, Section, V3 } from "./types";

const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
/** The robot drives along X, and Y is its left side */
const FACES: [name: string, out: V3, up: V3][] = [
  ["Front", [1, 0, 0], [0, 0, 1]], ["Back", [-1, 0, 0], [0, 0, 1]], ["Left", [0, 1, 0], [0, 0, 1]], ["Right", [0, -1, 0], [0, 0, 1]], ["Top", [0, 0, 1], [1, 0, 0]], ["Bottom", [0, 0, -1], [1, 0, 0]],
];
const HALF = 25;
const STEPS = [1, 0, -1].flatMap((up) => [-1, 0, 1].map((side) => [side, up] as const));

function Cube() {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const view = viewport.view!;
    view.onTurn = (camera) => {
      const e = camera.matrixWorldInverse.elements;
      // Y of the page goes down
      if (box.current) box.current.style.transform = `matrix3d(${[0, 4, 8].flatMap((c) => [e[c]!, -e[c + 1]!, e[c + 2]!, 0]).map((x) => x.toFixed(4)).join()},0,0,0,1)`;
    };
    view.invalidate();
    return () => void (view.onTurn = null);
  }, []);
  return (
    <div className="cube">
      <div ref={box}>
        {FACES.map(([name, out, up]) => {
          const right = cross(up, out);
          const matrix = [...right, 0, ...up.map((x) => -x), 0, ...out, 0, ...out.map((x) => x * HALF), 1];
          return (
            <div key={name} style={{ transform: `matrix3d(${matrix.join()})` }}>
              <span>{t(name)}</span>
              {STEPS.map(([a, b]) => {
                const side = out.map((x, i) => x + right[i]! * a + up[i]! * b) as V3;
                // Exactly from above the camera would not know its direction
                if (!side[0] && !side[1]) side[0] = -0.0001 * side[2];
                return <i key={`${a}${b}`} {...(!a && !b && { "aria-label": t("View: {0}", t(name)), role: "button" })} onClick={() => viewport.view!.from(side)} />;
              })}
            </div>
          );
        })}
      </div>
    </div>
  );
}

const MODES: [Look["mode"], string, string][] = [["edges", "cube", "Faces with edges"], ["plain", "solid", "Faces only"], ["wires", "wires", "Edges only"], ["clear", "clear", "See through"]];

export function LookTools({ simple }: { simple: boolean }) {
  const now = useStore((x) => x.settings?.look);
  const section = useStore((x) => x.section);
  if (!now) return null;
  const key = (id: string) => commands().find((c) => c.id === id)?.key;
  return (
    <div className="looks">
      <Cube />
      {!simple && <div className="tools">
        <button title={`${now.flat ? t("Parallel lines stay parallel") : t("Things far away are smaller")} (${key("flat")})`} aria-label={t("Parallel view")} aria-pressed={now.flat} onClick={() => look({ flat: !now.flat })}><Icon name="flat" size={18} /></button>
        <button title={`${t("Cut")} (${key("section")})`} aria-label={t("Cut")} aria-pressed={!!section} onClick={() => cutWith(section ? null : { axis: 1, at: null, flip: false })}><Icon name="cut" size={18} /></button>
        <hr />
        {MODES.map(([mode, icon, name]) => <button key={mode} title={t(name)} aria-label={t(name)} aria-pressed={now.mode === mode} onClick={() => look({ mode })}><Icon name={icon} size={18} /></button>)}
      </div>}
    </div>
  );
}

export function cutWith(section: Section | null) {
  set({ section });
  viewport.view?.section(section);
}

export function SectionBar() {
  const section = useStore((x) => x.section);
  const scene = useStore((x) => x.scene);
  const [range, setRange] = useState<[number, number]>([0, 0]);
  useEffect(() => void (section && setRange(viewport.view!.section(section))), [section, scene]);
  if (!section) return null;
  const at = section.at ?? (range[0] + range[1]) / 2;
  return (
    <div className="float section">
      <b>{t("Cut")}</b>
      <span className="choice">{(["X", "Y", "Z"] as const).map((name, axis) => <button key={name} aria-pressed={section.axis === axis} onClick={() => cutWith({ axis: axis as 0, at: null, flip: section.flip })}>{name}</button>)}</span>
      <input type="range" aria-label={t("Place of the cut")} min={range[0]} max={range[1]} step="any" value={at} onChange={(e) => cutWith({ ...section, at: +e.target.value })} />
      <span className="num">{at.toFixed(0)} mm</span>
      <button className="icon" title={t("Other side")} aria-label={t("Other side")} onClick={() => cutWith({ ...section, at, flip: !section.flip })}><Icon name="swap" /></button>
      <button className="icon" title={t("Close")} aria-label={t("Close the cut")} onClick={() => cutWith(null)}><Icon name="x" /></button>
    </div>
  );
}
