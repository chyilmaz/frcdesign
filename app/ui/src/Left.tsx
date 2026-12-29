/** Left side: the tree of the project, the library and the assistant */
import { useEffect, useMemo, useRef, useState } from "react";
import { call } from "./api";
import { error, isTurkish, number, t } from "./i18n";
import { MakerFile } from "./Files";
import { Icon, Num, Pick } from "./parts";
import { specName, specValue } from "./specs";
import {
  assemblyOf, attempt, decide, doc, follow, instanceAt, mark, redraw, run, select, set, showProposal, useStore,
} from "./store";
import type { AiEvent, Assembly, Component, Turn } from "./types";

export function Left() {
  const [tab, setTab] = useState<"tree" | "library" | "ai">("tree");
  const proposal = useStore((x) => !!x.assistant?.proposal);
  const tabs = [["tree", t("Project")], ["library", t("Library")], ["ai", t("Assistant")]] as const;
  return (
    <aside className="left">
      <nav className="tabs">
        {tabs.map(([id, name]) => (
          <button key={id} aria-current={tab === id || undefined} onClick={() => setTab(id)}>
            {name}{id === "ai" && proposal && <b className="dot" />}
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
  const [naming, setNaming] = useState<string | null>(null);
  const row = useRef<HTMLDivElement>(null);
  useEffect(() => void row.current?.scrollIntoView({ block: "nearest" }), [selected?.join()]);
  /** With Shift all rows from the selected one to this one */
  const click = (e: React.MouseEvent, mine: string[]) => {
    const all = assembly.instances.filter((i) => !filter || i.name.toLowerCase().includes(filter) || i.source.type === "assembly");
    const [a, b] = [all.findIndex((i) => i.id === selected?.at(-1)), all.findIndex((i) => i.id === mine.at(-1))];
    if (!e.shiftKey || a < 0 || selected!.length !== mine.length) return select(mine, e.metaKey || e.ctrlKey || e.shiftKey);
    set({ also: all.slice(Math.min(a, b), Math.max(a, b) + 1).filter((i) => i.id !== selected!.at(-1)).map((i) => [...path, i.id]) });
    mark();
  };
  const menu = (e: React.MouseEvent, mine: string[]) => {
    e.preventDefault();
    if (!on.has(mine.join())) select(mine);
    set({ menu: [e.clientX, e.clientY] });
  };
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
            <div ref={selected?.join() === key ? row : undefined} className={`leaf${i.hidden ? " faint" : ""}`} aria-current={on.has(key) || undefined} onContextMenu={(e) => menu(e, mine)}>
              {child ? (
                <button className="icon fold" aria-label={t("Open or close")} onClick={() => setOpen({ ...open, [key]: !shown })}><Icon name={shown ? "down" : "right"} size={12} /></button>
              ) : <span className="fold" />}
              {naming === key ? (
                <input autoFocus className="grow" aria-label={t("Name")} defaultValue={i.name} onFocus={(e) => e.target.select()} onBlur={(e) => {
                  const name = e.target.value.trim();
                  setNaming(null);
                  if (name && name !== i.name) void run({ do: "rename", id: i.id, name });
                }} onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === "Escape") e.currentTarget.value = i.name;
                  if (e.key === "Enter" || e.key === "Escape") e.currentTarget.blur();
                }} />
              ) : (
                <button className="name" onClick={(e) => click(e, mine)} onDoubleClick={() => setNaming(key)} onKeyDown={(e) => e.key === "F2" && setNaming(key)}>
                  <Icon name={child ? "group" : i.source.type === "component" ? "bolt" : "cube"} /><span className="cut">{i.name}</span>
                </button>
              )}
              {i.locked && <button className="icon locked" title={t("Unlock")} aria-label={t("Unlock")} onClick={() => run({ do: "lock", ids: [i.id], locked: false })}><Icon name="lock" size={13} /></button>}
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
    }).sort((a, b) => named(b) - named(a));
  }, [library, text, category]);
  const one = chosen ? library.get(chosen) : undefined;
  return (
    <>
      <div className="pad">
        <div className="search"><Icon name="search" /><input value={text} placeholder={t("Search components")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.stopPropagation()} /></div>
        <Pick label={t("Category")} value={category} onChange={setCategory} options={[["", t("All categories")], ...Object.entries(CATEGORIES).map(([k, n]) => [k, t(n)] as const)]} />
        {![...library.values()].some((c) => c.cad) && <button className="soft" onClick={() => set({ dialog: "parts" })}><Icon name="folder" />{t("Get the real shapes of parts")}</button>}
      </div>
      <div className="scroll">
        {found.map((c) => (
          <button key={c.id} className="component" aria-current={chosen === c.id || undefined} onClick={() => setChosen(c.id)} onDoubleClick={() => place(c)}>
            <span className="cut">{c.name}</span>
            <small className="cut">{c.manufacturer}</small>
            <i className={`status ${c.status}`} title={t(STATUS[c.status]!)} />
          </button>
        ))}
        {!found.length && <p className="hint">{t("Nothing found.")}</p>}
      </div>
      {one && <ComponentCard c={one} />}
    </>
  );
}

export async function place(c: Component, length?: number) {
  const touched = await run({ do: "put_instance", assembly: doc().root, instance: { name: c.name, source: { type: "component", key: c.id, ...(length && { length }) } } });
  if (touched?.[0]) select([touched[0]]);
}

export function ComponentCard({ c, placed }: { c: Component; placed?: boolean }) {
  const cut = c.shape?.kind === "tube" || c.shape?.kind === "hex_shaft";
  const [length, setLength] = useState(300);
  return (
    <div className="card">
      <h3>{c.name}</h3>
      <p className="muted">{[c.manufacturer, c.partNumber].filter(Boolean).join(" · ")}</p>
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
