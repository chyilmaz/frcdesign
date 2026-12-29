/** Left side: the tree of the project, the library and the assistant */
import { useEffect, useMemo, useRef, useState } from "react";
import { call } from "./api";
import { error, isTurkish, number, t } from "./i18n";
import { MakerFile } from "./Files";
import { Icon, Num, Pick } from "./parts";
import { specName, specValue } from "./specs";
import {
  s, assemblyOf, attempt, decide, doc, follow, instanceAt, leavesUnder, redraw, run, select, set, showProposal, useStore, viewport,
} from "./store";
import { ask, known, pause, sample } from "./thumbs";
import type { AiEvent, Assembly, Component, Turn } from "./types";

export function Left() {
  const full = useStore((x) => !!x.settings?.full);
  const parts = useStore((x) => x.scene.leaves.length);
  // An empty robot needs parts first
  const [tab, setTab] = useState<"tree" | "library" | "ai">(() => (s.settings?.full ? "tree" : "library"));
  const proposal = useStore((x) => !!x.assistant?.proposal);
  const tabs = [["library", t("Library")], ["tree", t("Parts")], ...(full ? [["ai", t("Assistant")] as const] : [])] as const;
  return (
    <aside className="left">
      <nav className="tabs">
        {tabs.map(([id, name]) => (
          <button key={id} aria-current={tab === id || undefined} onClick={() => setTab(id)}>
            {name}{id === "tree" && parts > 0 && ` (${parts})`}{id === "ai" && proposal && <b className="dot" />}
          </button>
        ))}
      </nav>
      {tab === "tree" && <Tree />}
      {tab === "library" && <Library />}
      {tab === "ai" && <Assistant />}
    </aside>
  );
}

// ---- project ---------------------------------------------------------------------------------------------------------

function Tree() {
  const state = useStore((x) => x.state);
  const joint = useStore((x) => x.joint);
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [filter, setFilter] = useState("");
  if (!state) return null;
  const d = state.document;
  const used = new Set(d.assemblies.flatMap((a) => a.instances.map((i) => (i.source.type === "part" ? i.source.id : ""))));
  const loose = d.parts.filter((p) => !used.has(p.id));
  const joints = d.assemblies.flatMap((a) => a.joints.filter((j) => j.kind !== "fixed").map((j) => ({ a, j })));
  return (
    <div className="scroll">
      <div className="search"><Icon name="search" /><input value={filter} placeholder={t("Filter")} onChange={(e) => setFilter(e.target.value)} onKeyDown={(e) => e.stopPropagation()} /></div>
      <Branch assembly={assemblyOf(d, d.root)!} path={[]} open={open} setOpen={setOpen} filter={filter.toLowerCase()} />
      {!d.assemblies.some((a) => a.instances.length) && (
        <div className="hint">
          <p>{t("The robot is empty.")}</p>
          <button className="soft" onClick={() => set({ dialog: "robot" })}>{t("Robot wizard")}</button>
          <button className="soft" onClick={() => set({ dialog: "template" })}>{t("Start from a template")}</button>
        </div>
      )}
      {loose.length > 0 && <h4>{t("Parts without a place")}</h4>}
      {loose.map((p) => (
        <div key={p.id} className="leaf">
          <Icon name="cube" /><span className="cut">{p.name}</span>
          <button className="icon" title={t("Place in the robot")} onClick={() => run({ do: "put_instance", assembly: d.root, instance: { name: p.name, source: { type: "part", id: p.id } } })}><Icon name="plus" /></button>
        </div>
      ))}
      {joints.length > 0 && <h4>{t("Joints")}</h4>}
      {joints.map(({ a, j }) => (
        <button key={j.id} className="leaf" aria-current={joint === j.id || undefined} onClick={() => (select(null), set({ joint: j.id }))} title={a.name}>
          <Icon name={j.kind === "slider" ? "measure" : "rotate"} /><span className="cut">{j.name}</span>
        </button>
      ))}
    </div>
  );
}

function Branch({ assembly, path, open, setOpen, filter }: {
  assembly: Assembly; path: string[]; open: Record<string, boolean>; setOpen: (o: Record<string, boolean>) => void; filter: string;
}) {
  const selected = useStore((x) => x.selected);
  const also = useStore((x) => x.also);
  const d = useStore((x) => x.state!.document);
  const on = new Set([selected, ...also].map((p) => p?.join()));
  return (
    <div className={path.length ? "branch" : ""}>
      {assembly.instances.map((i) => {
        const mine = [...path, i.id];
        const key = mine.join();
        const child = i.source.type === "assembly" ? assemblyOf(d, i.source.id) : undefined;
        const hit = i.name.toLowerCase().includes(filter);
        const shown = open[key] ?? (!!filter || !!selected?.join().startsWith(`${key},`));
        if (filter && !hit && !child) return null;
        return (
          <div key={i.id}>
            <div className={`leaf${i.hidden ? " faint" : ""}`} aria-current={on.has(key) || undefined}>
              {child ? (
                <button className="icon fold" aria-label={t("Open or close")} onClick={() => setOpen({ ...open, [key]: !shown })}><Icon name={shown ? "down" : "right"} size={12} /></button>
              ) : <span className="fold" />}
              <button className="name" onClick={(e) => select(mine, e.metaKey || e.ctrlKey || e.shiftKey)}>
                <Icon name={child ? "group" : i.source.type === "component" ? "bolt" : "cube"} /><span className="cut">{i.name}</span>
              </button>
              <button className="icon hide" title={i.hidden ? t("Show") : t("Hide")} onClick={() => run({ do: "put_instance", assembly: assembly.id, instance: { ...i, hidden: !i.hidden } })}>
                <Icon name={i.hidden ? "off" : "eye"} size={14} />
              </button>
            </div>
            {child && shown && <Branch assembly={child} path={mine} open={open} setOpen={setOpen} filter={hit ? "" : filter} />}
          </div>
        );
      })}
    </div>
  );
}

// ---- library ---------------------------------------------------------------------------------------------------------

export const CATEGORIES: Record<string, string> = {
  motor: "Motors", motor_controller: "Motor controllers", swerve_module: "Swerve modules", gearbox: "Gearboxes", wheel: "Wheels", structure: "Structure",
  shaft: "Shafts", bearing: "Bearings", fastener: "Fasteners", power_transmission: "Chain and belt", sensor: "Sensors", electronics: "Electronics",
  power: "Power", pneumatics: "Pneumatics",
};
export const STATUS: Record<string, string> = {
  verified: "Read from the maker", reference: "From another collection", partial: "Some numbers are missing", local: "Added by your team",
};

function Library() {
  const library = useStore((x) => x.library);
  const [text, setText] = useState("");
  const [category, setCategory] = useState("");
  const [chosen, setChosen] = useState<string | null>(null);
  const found = useMemo(() => {
    const words = text.toLowerCase().split(/\s+/);
    // A hit in the name comes before a hit in the number or the maker
    const named = (c: Component) => +words.every((w) => c.name.toLowerCase().includes(w));
    return [...library.values()].filter((c) => {
      const all = `${c.id} ${c.name} ${c.manufacturer} ${c.partNumber ?? ""} ${c.category}`.toLowerCase();
      return (!category || c.category === category) && words.every((w) => all.includes(w));
    }).sort((a, b) => named(b) - named(a) || +drawn(b) - +drawn(a));
  }, [library, text, category]);
  const [maker, setMaker] = useState("");
  const makers = useMemo(() => [...new Set([...library.values()].map((c) => c.manufacturer).filter(Boolean))].sort((a, b) => a.localeCompare(b)), [library]);
  const shown = maker ? found.filter((c) => c.manufacturer === maker) : found;
  const one = chosen ? library.get(chosen) : undefined;
  const [many, setMany] = useState(60);
  useEffect(() => setMany(60), [text, category, maker]);
  return (
    <>
      <div className="pad">
        <div className="search"><Icon name="search" /><input value={text} placeholder={t("Search: motor, wheel, bearing…")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.stopPropagation()} /></div>
        <div className="two">
          <Pick label={t("Category")} value={category} onChange={setCategory} options={[["", t("All categories")], ...Object.entries(CATEGORIES).map(([k, n]) => [k, t(n)] as const)]} />
          <Pick label={t("Maker")} value={maker} onChange={setMaker} options={[["", t("All makers")], ...makers.map((m) => [m, m] as const)]} />
        </div>
        {![...library.values()].some((c) => c.cad) && <button className="soft" onClick={() => set({ dialog: "parts" })}><Icon name="folder" />{t("Get the real shapes of parts")}</button>}
      </div>
      <div className="scroll" onScroll={(e) => { const x = e.currentTarget; pause(); if (many < shown.length && x.scrollTop + 3 * x.clientHeight > x.scrollHeight) setMany(many + 30); }}>
        <div className="tiles">
          {shown.slice(0, many).map((c) => <Tile key={c.id} c={c} chosen={chosen === c.id} onAbout={() => setChosen(chosen === c.id ? null : c.id)} />)}
        </div>
        {!shown.length && <p className="hint">{t("Nothing found.")}</p>}
      </div>
      {one && <ComponentCard key={one.id} c={one} />}
    </>
  );
}

const drawn = (c: Component) => !!c.shape || !!c.envelopeMm || !!c.cad;

/** A part of the library: a click puts it next to the robot */
function Tile({ c, chosen, onAbout }: { c: Component; chosen: boolean; onAbout: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const name = `${c.id} ${c.cad?.fileName ?? ""}`;
  const [picture, setPicture] = useState(() => known(c.id));
  const can = drawn(c);
  useEffect(() => {
    if (picture !== undefined || !can) return;
    let back = () => {};
    // Only what the person sees gets a picture
    const watch = new IntersectionObserver(([e]) => (back(), e!.isIntersecting && (back = ask(c.id, setPicture))), { rootMargin: "80px" });
    watch.observe(box.current!);
    return () => (watch.disconnect(), back());
  }, [name, picture]);
  return (
    <div ref={box} className="component" aria-current={chosen || undefined}>
      <button className="add" disabled={!can} title={t("Put {0} in the robot", c.name)} aria-label={c.name} onClick={() => place(c)}>
        <i>{picture ? <img src={picture} alt="" draggable={false} /> : <Icon name="cube" size={26} />}</i>
        <span>{c.name}</span>
      </button>
      <button className="icon about" title={t("About this part")} aria-label={t("About {0}", c.name)} onClick={onAbout}><Icon name="info" size={15} /></button>
    </div>
  );
}

/** Puts a component on the floor next to the robot, on the side of the person */
export async function place(c: Component, length = c.shape?.kind === "tube" || c.shape?.kind === "hex_shaft" ? 300 : undefined) {
  const view = viewport.view!;
  const robot = view.bounds();
  const body = robot.isEmpty() ? null : await sample(c.id, length).catch(() => null);
  const at = [0, 0, 0];
  if (body?.solid) {
    const { low, high } = body.solid;
    at[0] = Math.round((robot.min.x + robot.max.x) / 2 - (low[0]! + high[0]!) / 2);
    at[1] = Math.round(robot.min.y - 30 - high[1]!);
    at[2] = Math.round((robot.min.z - low[2]!) * 100) / 100;
  }
  const touched = await run({ do: "put_instance", assembly: doc().root, instance: { name: c.name, source: { type: "component", key: c.id, ...(length && { length }) }, transform: { at, rotation: [0, 0, 0, 1] } } });
  if (!touched?.[0]) return;
  select([touched[0]]);
  view.see(leavesUnder([touched[0]]));
}

export function ComponentCard({ c, placed }: { c: Component; placed?: boolean }) {
  const cut = c.shape?.kind === "tube" || c.shape?.kind === "hex_shaft";
  const [length, setLength] = useState(300);
  const [open, setOpen] = useState(!!s.settings?.full);
  return (
    <div className="card">
      <h3>{c.name}</h3>
      <p className="muted">{[c.manufacturer, c.partNumber].filter(Boolean).join(" · ")}</p>
      <details open={open} onToggle={(e) => setOpen(e.currentTarget.open)}><summary>{t("Details")}</summary>
      <p>{isTurkish() ? c.description_tr : c.description_en}</p>
      <dl>
        <dt>{t("Mass")}</dt><dd>{c.massKg ? `${number(c.massKg, 3)} kg` : t("unknown")}</dd>
        {c.envelopeMm && <><dt>{t("Size")}</dt><dd>{c.envelopeMm.map((v) => number(v)).join(" × ")} mm</dd></>}
        {Object.entries(c.specs).filter(([, v]) => v !== null).map(([k, v]) => {
          const [name, unit] = specName(k);
          return <span key={k} className="pair"><dt>{name}</dt><dd>{specValue(v, unit)}</dd></span>;
        })}
      </dl>
      <MakerFile c={c} />
      <p className="small"><i className={`status ${c.status}`} /> {t(STATUS[c.status]!)}{c.verified && `, ${c.verified}`}</p>
      {c.sources.map((x) => <p key={x.url} className="small cut"><a href={x.url} target="_blank" rel="noreferrer">{x.url.replace(/^https:\/\/(www\.)?/, "")}</a></p>)}
      </details>
      {!placed && (
        <div className="line">
          {cut && <Num label={t("Length")} value={length} unit="mm" min={1} onChange={(v) => v && setLength(v)} />}
          <button className="main" disabled={!c.shape && !c.envelopeMm} onClick={() => place(c, cut ? length : undefined)}>{t("Add to robot")}</button>
        </div>
      )}
      {!placed && !c.shape && !c.envelopeMm && <p className="small muted">{t("The maker gives no size, so there is nothing to place.")}</p>}
    </div>
  );
}

// ---- assistant -------------------------------------------------------------------------------------------------------

const SPECIALISTS = [
  ["", "Decides itself"], ["mechanical", "Mechanical"], ["drivetrain", "Drivetrain"], ["electrical", "Electrical"], ["manufacturing", "Manufacturing"],
  ["simulation", "Simulation"], ["rules", "Rules"],
] as const;

function Assistant() {
  const a = useStore((x) => x.assistant);
  const settings = useStore((x) => x.settings);
  const preview = useStore((x) => !!x.preview);
  const selected = useStore((x) => x.selected);
  const [text, setText] = useState("");
  const [who, setWho] = useState("");
  const end = useRef<HTMLDivElement>(null);
  useEffect(() => void follow(), []);
  useEffect(() => void end.current?.scrollIntoView({ block: "end" }), [a?.talk.length, a?.events.length, a?.busy]);
  const ready = settings?.providers.some((p) => p.enabled && p.model && (p.local || !settings.local_only));
  const send = () =>
    attempt(async () => {
      const at = selected && instanceAt(selected);
      set({ assistant: await call("ask", { text, specialist: who, selection: at ? [`${at.instance.name} (${at.instance.id})`] : [] }), preview: null });
      setText("");
      await redraw();
      await follow();
    });
  return (
    <>
      <div className="scroll talk">
        {!a?.talk.length && (
          <div className="hint">
            <p>{t("Ask a question or describe a change. The assistant works on a copy; you decide if it goes into the project.")}</p>
            {!ready && <button className="soft" onClick={() => set({ dialog: "settings" })}>{t("Choose a model")}</button>}
          </div>
        )}
        {a?.talk.map((x, i) => <TurnView key={i} turn={x} />)}
        {a?.busy && <><Steps events={a.events} /><p className="working">{t("Working…")}</p></>}
        {a?.proposal && (
          <div className="proposal">
            <h3>{t("Proposal")}</h3>
            <ul>{a.proposal.changes.map((c, i) => <li key={i}>{c}</li>)}</ul>
            {a.proposal.problems.map((p, i) => <p key={i} className="err small">{p}</p>)}
            <div className="line">
              <button className="soft" aria-pressed={preview} onClick={() => showProposal(!preview)}>{preview ? t("Show project") : t("Preview")}</button>
              <button className="soft" onClick={() => decide("reject")}>{t("Discard")}</button>
              <button className="main" onClick={() => decide("accept")}>{t("Accept")}</button>
            </div>
          </div>
        )}
        <div ref={end} />
      </div>
      <div className="ask">
        <textarea
          value={text} rows={3} placeholder={t("For example: add a 700 × 650 mm swerve chassis")} aria-label={t("Request")} onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter" && !e.shiftKey && text.trim() && !a?.busy) (e.preventDefault(), send());
          }}
        />
        <div className="line">
          <Pick label={t("Specialist")} value={who} onChange={setWho} options={SPECIALISTS.map(([k, n]) => [k, t(n)] as const)} />
          {a?.busy ? <button className="main" onClick={() => call("stop")}><Icon name="stop" />{t("Stop")}</button>
            : <button className="main" disabled={!text.trim() || !ready} onClick={send}><Icon name="send" />{t("Send")}</button>}
        </div>
      </div>
    </>
  );
}

function TurnView({ turn }: { turn: Turn }) {
  return (
    <div className="turn">
      <p className="request">{turn.request}</p>
      {turn.events && <Steps events={turn.events} closed />}
      {turn.answer && <p className="answer">{turn.answer}</p>}
      {turn.error && <p className="err">{error(turn.error)}</p>}
      {turn.model && <p className="small muted">{turn.model} · {number(turn.tokens ?? 0, 0)} {t("tokens")}{turn.decision && ` · ${turn.decision === "accepted" ? t("accepted") : t("discarded")}`}</p>}
    </div>
  );
}

function Steps({ events, closed }: { events: AiEvent[]; closed?: boolean }) {
  const tools = events.filter((e) => e.event === "tool" || e.event === "fallback");
  if (!tools.length) return null;
  return (
    <details open={!closed} className="steps">
      <summary>{t("Steps: {0}", tools.length)}</summary>
      {tools.map((e, i) => e.event === "tool" ? (
        <details key={i}>
          <summary className={e.failed ? "err" : ""}>{e.who !== "lead" && `${e.who}: `}{e.name}</summary>
          <pre>{JSON.stringify(e.input, null, 1)}</pre>
          <pre>{e.answer}</pre>
        </details>
      ) : <p key={i} className="warn small">{e.name}: {e.reason}</p>)}
    </details>
  );
}
