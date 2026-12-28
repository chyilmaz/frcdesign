import { invoke } from "@tauri-apps/api/core";
import { Matrix4 } from "three";

interface Child {
  name: string;
  product: string;
  at: [number, number, number];
  /** Degrees about the Z axis */
  turn: number;
}

interface Part {
  name: string;
  volume: number;
  vertices: number;
  triangles: number;
}

interface Answer {
  root: string;
  parts: Part[];
  children: Record<string, Child[]>;
  ms: number;
}

export interface Mesh extends Part {
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  /** World transform of each instance and its node */
  instances: Node[];
}

export interface Node {
  name: string;
  product: string;
  path: string[];
  world: Matrix4;
  parent: Node | null;
  children: Node[];
  /** Place in the instance list of a part; not set for an assembly */
  instance?: { part: number; index: number };
}

export interface Model {
  root: Node;
  parts: Mesh[];
  /** Time of the geometry process and time until the core had its answer, in ms */
  ms: { geometry: number; core: number };
  bytes: number;
}

export function split(data: ArrayBuffer): { answer: unknown; coreMs: number; body: number } {
  const length = new DataView(data).getUint32(0, true);
  const header = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, length)));
  return { answer: header.answer, coreMs: header.core_ms, body: 4 + length };
}

export function decode(data: ArrayBuffer): Model {
  const { answer: raw, coreMs, body } = split(data);
  const answer = raw as Answer;
  let offset = body;
  const take = <T>(type: new (b: ArrayBuffer, o: number, n: number) => T, count: number): T => {
    const part = new type(data, offset, count);
    offset += count * 4;
    return part;
  };
  const parts = answer.parts.map((p) => ({
    ...p,
    positions: take(Float32Array, p.vertices * 3),
    normals: take(Float32Array, p.vertices * 3),
    indices: take(Uint32Array, p.triangles * 3),
    instances: [] as Node[],
  }));
  if (offset !== data.byteLength) throw new Error(`${data.byteLength - offset} bytes are left`);

  const place = (name: string, product: string, world: Matrix4, parent: Node | null): Node => {
    const node: Node = { name, product, path: parent ? [...parent.path, name] : [], world, parent, children: [] };
    const part = parts.findIndex((p) => p.name === product);
    if (part >= 0) node.instance = { part, index: parts[part]!.instances.push(node) - 1 };
    node.children = (answer.children[product] ?? []).map((c) => {
      const local = new Matrix4().makeRotationZ((c.turn * Math.PI) / 180).setPosition(...c.at);
      return place(c.name, c.product, local.premultiply(world), node);
    });
    return node;
  };
  const root = place(answer.root, answer.root, new Matrix4(), null);
  return { root, parts, ms: { geometry: answer.ms, core: coreMs }, bytes: data.byteLength };
}

export const request = (op: string) => invoke<ArrayBuffer>("job", { op });

export function leaves(node: Node): Node[] {
  return node.instance ? [node] : node.children.flatMap(leaves);
}
