/** Shows where the wheels of a swerve chassis point while it drives, turns or holds its place */
import { useEffect, useState } from "react";
import { ArrowHelper, BoxGeometry, Group, Mesh, MeshStandardMaterial, Vector3 } from "three";
import { t } from "./i18n";
import { Num, Pick } from "./parts";
import { s, useStore, viewport } from "./store";

type Mode = "off" | "drive" | "turn" | "hold";
const MODES: [Mode, string][] = [["off", "Swerve: off"], ["drive", "Swerve: drive"], ["turn", "Swerve: turn"], ["hold", "Swerve: X position"]];
let kept: { mode: Mode; angle: number } = { mode: "off", angle: 0 };
let group: Group | null = null;

/** The robot looks to +X, and 90° is its left side. The module stands with its wheel on its own origin. */
function draw(places: Vector3[], ups: Vector3[]) {
  const view = viewport.view;
  if (!view) return;
  if (!group) view.over.add((group = new Group()));
  for (const o of [...group.children]) {
    group.remove(o);
    o.traverse((x) => ((x as Mesh).geometry?.dispose(), ((x as Mesh).material as MeshStandardMaterial | undefined)?.dispose()));
  }
  const middle = places.reduce((a, p) => a.add(p), new Vector3()).divideScalar(places.length || 1);
  const turn = (kept.angle * Math.PI) / 180;
  if (kept.mode !== "off") places.forEach((p, i) => {
    // A module that lies on its side has no direction
    if (Math.abs(ups[i]!.z) < 0.99) return;
    const out = p.clone().sub(middle).setZ(0);
    const ahead = new Vector3(Math.cos(turn), Math.sin(turn), 0);
    const way = kept.mode === "drive" || out.length() < 1 ? ahead : kept.mode === "turn" ? new Vector3(-out.y, out.x, 0).normalize() : out.normalize();
    const wheel = new Mesh(new BoxGeometry(100, 38, 6), new MeshStandardMaterial({ color: 0xe4003a, depthTest: false, transparent: true, opacity: 0.85 }));
    wheel.position.set(p.x, p.y, p.z + 60);
    wheel.rotation.z = Math.atan2(way.y, way.x);
    wheel.renderOrder = 5;
    group!.add(wheel);
    if (kept.mode === "hold") return;
    const arrow = new ArrowHelper(way, new Vector3(p.x, p.y, p.z + 60), 190, 0xe4003a, 45, 32);
    arrow.traverse((x) => { const m = (x as Mesh).material as MeshStandardMaterial | undefined; if (m) (m.depthTest = false, x.renderOrder = 6); });
    group!.add(arrow);
  });
  view.invalidate();
}

export function Swerve() {
  const [now, setNow] = useState(kept);
  const [scene, library] = [useStore((x) => x.scene), useStore((x) => x.library)];
  const modules = scene.leaves.filter((l) => !l.hidden && library.get(scene.shapes[l.shape]?.origin.component ?? "")?.category === "swerve_module");
  const change = (by: Partial<typeof kept>) => setNow((kept = { ...kept, ...by }));
  useEffect(() => {
    draw(modules.map((l) => new Vector3(l.matrix[12], l.matrix[13], l.matrix[14])), modules.map((l) => new Vector3(l.matrix[8], l.matrix[9], l.matrix[10])));
  }, [now, scene, library]);
  // The picture belongs to this page of the window
  useEffect(() => () => draw([], []), []);
  if (!modules.length || s.preview) return null;
  return (
    <span className="line swerve">
      <Pick label={t("Swerve")} value={now.mode} onChange={(mode) => change({ mode })} options={MODES.map(([m, name]) => [m, t(name)] as const)} />
      {now.mode === "drive" && <Num label={t("Direction to the left")} value={now.angle} unit="deg" min={-180} max={180} onChange={(v) => change({ angle: v ?? 0 })} />}
    </span>
  );
}
