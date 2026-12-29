/**
 * Numbers of the older application for legacy.mjs. It calls the program of that application, which is not in this repository.
 * Run in a copy of it: node_modules/.bin/tsx <this file> <output directory>. It needs ../results with the three large robots.
 */
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
const base = process.cwd();
const lib = (p: string) => import(/* @vite-ignore */ `${base}/${p}`);
const { LibraryStore } = await lib('server/library');
const { setLibrary, libraryItem } = await lib('src/library/registry');
const { parseProject, emptyProject } = await lib('src/model/schema');
const { partBox, robotBox } = await lib('src/model/bounds');
const { massReport, partMass } = await lib('src/model/mass');
const { placements } = await lib('src/model/joints');
const { orientMatrix, applyMat } = await lib('src/model/orient');
const { buildMechanism, solve, bodyTransforms } = await lib('src/kinematics/mechanism');
const { TEMPLATES, buildTemplate, fitParams } = await lib('src/templates/index');
const { MAKERS, defaults, readValues } = await lib('src/maker/makers');
setLibrary(new LibraryStore('library').items());
const out = process.argv[2]!; mkdirSync(out, { recursive: true });
function real(p: any) {
  const g = p.kind === 'library' ? libraryItem(p.item)?.geometry : null;
  if (!g) return partBox(p);
  const R = orientMatrix(p.orient), lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9];
  for (let i = 0; i < 8; i++) applyMat(R, [i & 1 ? g.max[0] : g.min[0], i & 2 ? g.max[1] : g.min[1], i & 4 ? g.max[2] : g.min[2]]).forEach((v: number, d: number) => { lo[d] = Math.min(lo[d]!, v + p.position[d]); hi[d] = Math.max(hi[d]!, v + p.position[d]); });
  return { min: lo, max: hi };
}
function dump(name: string, raw: unknown) {
  const p = parseProject(raw), m = buildMechanism(p);
  // Each free value at 40 % of its range, or 50 where there is no limit
  const v: Record<string, number> = {};
  for (const x of m.vars) v[x.id] = Number.isFinite(x.hi) ? x.hi * 0.4 : 50;
  const solved = m.loops.length ? null : v;
  const T = solved && bodyTransforms(m, v);
  const moved = T ? Object.fromEntries(p.parts.map((q: any) => { const r = T[m.bodyOf.get(q.id)]; return [q.id, r]; })) : null;
  writeFileSync(`${out}/${name}.dump.json`, JSON.stringify({
    parts: p.parts.map((q: any) => ({ id: q.id, name: q.name, kind: q.kind, maker: q.maker, item: q.item, box: real(q), grams: partMass(q).grams })),
    box: robotBox(p.parts), mass: massReport(p), screws: p.joints.flatMap((j: any) => { const at = placements({ ...p, joints: [j] }); const names = [j.a, j.b].map((i) => { const q = p.parts.find((x: any) => x.id === i); return q.item ?? q.kind; }); return at.map((x: any) => ({ ...x, between: names.join(' + ') })); }), bodies: m.bodies.length, motions: p.motions.length, loops: m.loops.map((l: any) => l.m.name), locked: m.locked, vars: v, moved,
  }));
  writeFileSync(`${out}/${name}.json`, JSON.stringify(raw));
}
for (const n of ['big551', 'largest-wizard', 'rebuilt']) dump(n, JSON.parse(readFileSync(`${base}/../results/${n}.json`, 'utf8')));
for (const t of TEMPLATES) try { dump(`t-${t.id}`, buildTemplate(t.id, fitParams(t))); } catch (e) { console.log(t.id, String(e).slice(0, 200)); }
// One part of each kind and maker, with the volume of the real solid of OpenCascade
const { initOC, localShape, buildShape } = await lib('src/geometry/cad');
const { pathToFileURL } = await import('node:url');
const occ = await import(pathToFileURL(`${base}/node_modules/replicad-opencascadejs/dist/replicad_single.js`).href);
const { measureVolume } = await lib('node_modules/replicad/dist/replicad.js');
await initOC(occ.default as never, { wasmBinary: readFileSync(`${base}/node_modules/replicad-opencascadejs/dist/replicad_single.wasm`) });
const parts: any[] = [];
const madeOf = { material: 'al6061', infill: 100, walls: 3, measuredWeight: null };
const push = (p: any) => parts.push({ ...madeOf, id: `p${parts.length}`, name: `${p.maker ?? p.kind} ${parts.length}`, position: [(parts.length % 10) * 400, Math.floor(parts.length / 10) * 400, 0], orient: parts.length % 24, ...p });
push({ kind: 'profile', width: 50.8, height: 25.4, wall: 3.175, length: 300, holeDiameter: 5 });
push({ kind: 'profile', width: 50.8, height: 25.4, wall: 1.5875, length: 333, holeDiameter: 4.9, holeFaces: 'x', holePitch: 25.4, holeEdge: 12.7 });
push({ kind: 'profile', width: 25.4, height: 50.8, wall: 1.5875, length: 200, holeFaces: 'y' });
push({ kind: 'profile', width: 40, height: 20, wall: 2, length: 200, holeFaces: 'yok' });
push({ kind: 'plate', width: 150, depth: 100, thickness: 6.35 });
push({ kind: 'plate', width: 150, depth: 100, thickness: 6.35, bore: 28.6, boltCircle: 50.8, boltStep: 45 });
push({ kind: 'plate', width: 150, depth: 90, thickness: 5, bore: 20, boltCircle: 50.8, boltStep: 30, holeDiameter: 4 });
const c = { kind: 'custom', width: 200, depth: 120, thickness: 6, cornerRadius: 8, holes: [], pockets: [] };
push({ ...c, holes: [{ type: 'izgara', x: 12, y: 12, nx: 4, ny: 2, dx: 20, dy: 30, d: 5 }, { type: 'cember', x: 150, y: 60, circle: 50, n: 6, angle: 15, d: 5 }, { type: 'oval', x: 60, y: 95, length: 40, angle: 30, d: 6 }], pockets: [{ x: 100, y: 80, w: 25, h: 30, r: 4 }] });
push({ ...c, notch: { w: 60, h: 40 }, cuts: [{ corner: 0, x: 30, y: 20 }, { corner: 1, x: 10, y: 50 }, { corner: 3, x: 20, y: 20 }] });
push({ ...c, width: 200, depth: 150, cornerRadius: 10, points: [[0, 0], [200, 20], [180, 150], [100, 70], [20, 130]] });
push({ ...c, width: 90, depth: 60, cornerRadius: 29.99 });
push({ ...c, width: 100, depth: 60, cornerRadius: 0, rough: true });
push({ kind: 'bracket', size: 50.8, height: 50.8, thickness: 3.175, holeDiameter: 5 });
push({ kind: 'gusset', size: 101.6, armWidth: 25.4, thickness: 3.175, holeDiameter: 5 });
push({ kind: 'gusset', size: 120, armWidth: 50.8, thickness: 3.175, holeDiameter: 5 });
push({ kind: 'shaft', shape: 'altigen', across: 12.7, bore: 0, length: 200, tapped: true });
push({ kind: 'shaft', shape: 'altigen', across: 12.7, bore: 5, length: 200 });
push({ kind: 'shaft', shape: 'yuvarlak', across: 25.4, bore: 20, length: 200 });
const more: Record<string, any[]> = {
  ara: [{}, { sekil: 1 }, { flans: 20 }], disli: [{}, { dis: 41, gobek_boy: 10, gobek: 3 }, { olcu: 1, dis: 100, cember: 1 }], kasnak: [{}, { flans: 0, profil: 1, dis: 60 }, { gobek_boy: 8 }],
  makara: [{ cap: 25 }, { gobek: 3 }], kosebent: [{}, { destek: 1 }], tapa: [{}, { baslik: 0 }], acili: [{}, { aci: 0 }, { aci: 45, destek: 1, en: 60 }], topuz: [{}, { vida: 3, girinti: 9 }], kutu: [{}, { parca: 1 }],
  oyun: [{}, { sekil: 1 }, { sekil: 2 }], saha: [{}, { sekil: 1 }, { sekil: 2 }, { sekil: 3 }], silindir: [{}, { parca: 1 }], klips: [{}, { delik: 0, adet: 1 }],
};
for (const m of MAKERS) if (!m.image && m.id !== 'plaka' && m.id !== 'anahtarlik') for (const over of more[m.id] ?? [{}]) {
  const values = { ...defaults(m), ...over }, e = readValues(m, values).error;
  if (e) { console.log(m.id, JSON.stringify(over), e); continue; }
  push({ kind: 'model', maker: m.id, values, volume: 1, area: 1, centroid: [0, 0, 0] });
}
push({ kind: 'plate', width: 150, depth: 100, thickness: 6.35, orient: [Math.cos(0.4), 0, Math.sin(0.4) * 0.6, Math.sin(0.4) * 0.8] });
const { measureShapeVolumeProperties } = await lib('node_modules/replicad/dist/replicad.js');
const solids: any[] = [];
for (const p of parseProject({ ...emptyProject('k'), parts }).parts as any[]) {
  let s: any; try { s = localShape(p); } catch (e) { console.log(p.name, String(e)); continue; } const props = measureShapeVolumeProperties(s);
  if (p.kind === 'model') Object.assign(parts.find((q) => q.id === p.id), { volume: props.volume, centroid: props.centerOfMass });
  const [min, max] = buildShape(p).boundingBox.bounds;
  solids.push({ id: p.id, name: p.name, over: p.values, volume: props.volume, center: props.centerOfMass, box: { min, max } });
}
const all = { ...emptyProject('Every kind'), parts };
parseProject(all);
writeFileSync(`${out}/kinds.json`, JSON.stringify(all));
writeFileSync(`${out}/kinds.solids.json`, JSON.stringify(solids));
console.log(solids.length, 'solids');
process.exit(0);
