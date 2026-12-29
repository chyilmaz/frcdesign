/** Pictures of the robot for files. The view of the person is the same after them. */
import { s, viewport } from "./store";
import type { SceneData, V3 } from "./types";

const FROM: V3 = [-1, -1, 0.75];

/** Paper is white, so the pictures are light in a dark window too */
function light<T>(work: () => T): T {
  const { dataset } = document.documentElement;
  const old = dataset.theme;
  dataset.theme = "light";
  viewport.view!.theme(true);
  try {
    return work();
  } finally {
    if (old) dataset.theme = old;
    else delete dataset.theme;
    viewport.view!.theme();
  }
}

/** PNG as base64 from the place of the person's camera */
export const nowPicture = () => {
  const { camera, controls } = viewport.view!;
  const way = camera.position.clone().sub(controls.target).toArray() as V3;
  return viewport.view!.picture(way, null, 3000, 2000);
};

/** A small picture for the list of projects, or nothing while the view shows something else */
export const projectPicture = (): string | null =>
  s.preview || s.driving || s.sketch || !s.scene.leaves.some((l) => !l.hidden) ? null : light(() => viewport.view!.aside(s.scene, s.bodies, () => viewport.view!.picture(FROM, null, 480, 320)));

/** One picture for each assembly in the robot, by the ID of the assembly */
export function assemblyPictures(most = 40): Record<string, string> {
  const d = s.state!.document;
  const sources = new Map(d.assemblies.flatMap((a) => a.instances.map((i) => [i.id, i.source] as const)));
  // The first place of each assembly is enough
  const places = new Map<string, string[]>([[d.root, []]]);
  for (const { path } of s.scene.leaves)
    path.forEach((id, k) => {
      const source = sources.get(id);
      if (source?.type === "assembly" && !places.has(source.id)) places.set(source.id, path.slice(0, k + 1));
    });
  const view = viewport.view!;
  return light(() => Object.fromEntries([...places].slice(0, most).flatMap(([id, at]) => {
    const inside = s.scene.leaves.map((l) => at.every((x, k) => l.path[k] === x));
    if (!s.scene.leaves.some((l, i) => inside[i] && !l.hidden)) return [];
    const scene: SceneData = { ...s.scene, leaves: s.scene.leaves.map((l, i) => ({ ...l, hidden: l.hidden || !inside[i] })) };
    return [[id, view.aside(scene, s.bodies, () => view.picture(FROM, inside, 900, 600))]];
  })));
}
