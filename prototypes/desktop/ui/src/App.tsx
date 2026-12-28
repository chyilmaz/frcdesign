import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { decode, request, type Model, type Node } from "./model";
import { measure, type Measurement } from "./measure";
import { View } from "./view";

function Row({ node, depth, selected, select }: { node: Node; depth: number; selected: Node | null; select: (n: Node) => void }) {
  const [open, setOpen] = useState(depth === 0);
  const inside = selected !== null && selected !== node && node.path.every((name, i) => selected.path[i] === name);
  const shown = open || inside;
  const row = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (selected === node) row.current?.scrollIntoView({ block: "nearest" });
  }, [selected, node]);
  return (
    <>
      <button
        ref={row}
        className={selected === node ? "row selected" : "row"}
        data-path={node.path.join("/")}
        style={{ paddingLeft: 8 + depth * 14 }}
        onClick={() => select(node)}
      >
        <span className="toggle" onClick={(e) => (e.stopPropagation(), setOpen(!shown))}>
          {node.children.length ? (shown ? "▾" : "▸") : ""}
        </span>
        {node.name}
        <span className="kind">{node.instance ? node.product : node.children.length}</span>
      </button>
      {shown && node.children.map((c) => <Row key={c.name} node={c} depth={depth + 1} selected={selected} select={select} />)}
    </>
  );
}

export function App() {
  const place = useRef<HTMLDivElement>(null);
  const view = useRef<View>(null);
  const [model, setModel] = useState<Model | null>(null);
  const [selected, setSelected] = useState<Node | null>(null);
  const [error, setError] = useState("");

  const select = useCallback((node: Node | null) => {
    setSelected(node);
    view.current?.highlight(node);
  }, []);

  const load = useCallback(async () => {
    try {
      const next = decode(await request("model"));
      view.current!.load(next);
      setSelected(null);
      setModel(next);
      setError("");
      return next;
    } catch (e) {
      setError(String(e)); // the last picture stays
      throw e;
    }
  }, []);

  useEffect(() => {
    const window = performance.now();
    const v = (view.current = new View(place.current!));
    v.onSelect = select;
    (async () => {
      const m = await invoke<Measurement | null>("measurement");
      if (m) return measure(m, v, load, window);
      await load();
      v.fit();
    })().catch((e) => setError(String(e)));
  }, [load, select]);

  const part = selected?.instance && model ? model.parts[selected.instance.part] : null;
  return (
    <div className="app">
      <nav className="side">{model && <Row node={model.root} depth={0} selected={selected} select={select} />}</nav>
      <main className="view" ref={place} />
      <footer className="status">
        {error && (
          <span className="error" role="alert">
            {error} <button onClick={() => load().catch(() => {})}>Load again</button>
          </span>
        )}
        {model && (
          <span>
            {model.parts.reduce((n, p) => n + p.instances.length, 0)} instances of {model.parts.length} parts
          </span>
        )}
        {selected && (
          <span id="selection">
            {selected.path.join(" / ") || selected.name}
            {part && ` · ${part.name} · ${part.volume.toFixed(1)} mm³`}
          </span>
        )}
      </footer>
    </div>
  );
}
