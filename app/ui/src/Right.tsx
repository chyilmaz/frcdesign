/** Right side: everything about the selection */
import { useEffect, useState } from "react";
import { call } from "./api";
import { commands } from "./commands";
import { BASE, KINDS, type FieldSpec, make, onFace, read, write } from "./features";
import { error, number, t } from "./i18n";
import { ComponentCard } from "./Left";
import { type Entry, itemEntries, openMenu } from "./Menu";
import { changeNumbers } from "./Make";
import { Check, Icon, Num, Pick, Row, Text } from "./parts";
import { SidePanel } from "./Tools";
import { Who } from "./Team";
import { bodyOf, edgeOf, faceOf, instanceAt, leavesUnder, mark, redraw, run, s, set, useStore,  } from "./store";
import { PlateStrength } from "./PlateStrength";
import type { Assembly, Feature, Frame, Instance, Joint, Part, Season, Transform, V3 } from "./types";

export const MATERIALS: { key: string; name: string; density: number; color: string }[] = [];

export function Right({ hidden }: { hidden: boolean }) {
  const side = useStore((x) => x.side);
  const state = useStore((x) => x.state);
  const selected = useStore((x) => x.selected);
  const also = useStore((x) => x.also);
  const joint = useStore((x) => x.joint);
  if (!state) return <aside className="right" hidden={hidden} />;
  const at = selected && instanceAt(selected);
  const found = joint && state.document.assemblies.flatMap((a) => a.joints.map((j) => ({ a, j }))).find((x) => x.j.id === joint);
  return (
    <aside className="right" hidden={hidden}>
      <div className="scroll">
        {side ? <SidePanel side={side} /> : at ? <InstancePanel key={at.instance.id} assembly={at.assembly} instance={at.instance} path={selected} count={also.length + 1} />
          : found ? <JointPanel key={joint} assembly={found.a} joint={found.j} /> : <ProjectPanel />}
      </div>
    </aside>
  );
}

function ProjectPanel() {
  const d = useStore((x) => x.state!.document);
  const a = useStore((x) => x.analysis);
  const [title, setTitle] = useState("");
  const [seasons, setSeasons] = useState<Season[]>([]);
  useEffect(() => void call("seasons").then(setSeasons), []);
  return (
    <>
      <section className="robot">
        <h3><Icon name="cube" />{d.name}</h3>
        {a && a.parts > 0 && (
          <>
            <div className="weight"><b>{number(a.mass.mass_kg, 2)} kg</b>{a.mass.unknown.length > 0 && <small className="warn">{t("{0} parts without a known mass", a.mass.unknown.length)}</small>}</div>
          </>
        )}
        <details>
          <summary>{t("Details")}</summary>
          <Row name={t("Name")}><Text value={d.name} onChange={(name) => run({ do: "set_project", name })} /></Row>
          <Row name={t("Season")}><Pick label={t("Season")} value={String(d.season ?? "")} onChange={(y) => run({ do: "set_project", season: y ? +y : null })} options={[["", t("No season")], ...seasons.map((x) => [String(x.year), `${x.year} ${x.game}`] as const)]} /></Row>
          {a && a.parts > 0 && (
            <dl>
              <dt>{t("Centre of mass")}</dt><dd>{a.mass.center.map((v) => number(v, 0)).join(", ")} mm</dd>
              {a.extent.frame_perimeter > 0 && <><dt>{t("Frame perimeter")}</dt><dd>{number(a.extent.frame_perimeter, 0)} mm</dd></>}
            </dl>
          )}
        </details>
      </section>
      <section>
        <details open={d.notes.length > 0}><summary>{t("Notes")}</summary>
        {d.notes.map((n) => (
          <div key={n.id} className="note">
            <div className="line"><b className="grow">{n.name}</b><button className="icon" aria-label={t("Delete")} onClick={() => run({ do: "delete", ids: [n.id] })}><Icon name="trash" /></button></div>
            <Text area label={n.name} value={n.text} onChange={(text) => run({ do: "put_note", note: { ...n, text } })} />
            {n.source && <p className="small muted">{n.source}</p>}
          </div>
        ))}
        <div className="line">
          <input value={title} placeholder={t("Title of a new note")} onChange={(e) => setTitle(e.target.value)} onKeyDown={(e) => e.stopPropagation()} />
          <button className="soft" disabled={!title.trim()} onClick={() => (run({ do: "put_note", note: { name: title, text: "", source: "" } }), setTitle(""))}>{t("Add")}</button>
        </div>
        </details>
      </section>
      <section><p className="muted small">{t("Click a part to see its values. The right button opens a menu everywhere.")}</p></section>
    </>
  );
}

function InstancePanel({ assembly, instance, path, count }: { assembly: Assembly; instance: Instance; path: string[]; count: number }) {
  const d = useStore((x) => x.state!.document);
  const library = useStore((x) => x.library);
  const full = useStore((x) => !!x.settings?.full);
  const put = (i: Partial<Instance>) => run({ do: "put_instance", assembly: assembly.id, instance: { ...instance, ...i } });
  const source = instance.source;
  const part = source.type === "part" ? d.parts.find((p) => p.id === source.id) : undefined;
  const component = source.type === "component" ? library.get(source.key) : undefined;
  const fixed = assembly.joints.find((j) => j.child === instance.id);
  // The nearest thing that has it, from the item up to the whole
  const made = path.map((_, i) => instanceAt(path.slice(0, path.length - i), d)!.instance).map(({ source: x }) => (x.type === "part" ? d.parts : x.type === "assembly" ? d.assemblies : []).find((y) => x.type !== "component" && y.id === x.id)).find((x) => x?.make);
  const at = useStore((x) => x.scene.places[instance.id] ?? instance.transform).at;
  const move = (by: Transform) => run({ do: "move", assembly: assembly.id, instances: [instance.id], by, values: s.values });
  return (
    <>
      <Acts />
      <section>
        {count > 1 && <p className="muted">{t("{0} items selected", count)}</p>}
        <Row name={t("Name")}><Text value={instance.name} onChange={(name) => run({ do: "rename", id: instance.id, name })} /></Row>
        <div className="three">
          {(["X", "Y", "Z"] as const).map((n, i) => (
            <label key={n}><span>{n}</span>
              <Num label={n} value={at[i]} unit="mm" onChange={(v) => {
                const by: V3 = [0, 0, 0];
                by[i] = (v ?? 0) - at[i]!;
                move({ at: by, rotation: [0, 0, 0, 1] });
              }} />
            </label>
          ))}
        </div>
        <div className="line">
          {(["X", "Y", "Z"] as const).map((n, i) => (
            <button key={n} className="soft" title={t("Turn 90° about {0}", n)} onClick={() => {
              const h = Math.SQRT1_2;
              const q = [0, 0, 0, h] as [number, number, number, number];
              q[i] = h;
              // About the place of the instance: p' = p + q(x - p)
              const [x, y, z] = at;
              const turned: V3 = i === 0 ? [x, -z, y] : i === 1 ? [z, y, -x] : [-y, x, z];
              move({ at: at.map((v, k) => v - turned[k]!) as V3, rotation: q });
            }}><Icon name="rotate" size={13} />{n} 90°</button>
          ))}
        </div>
        {fixed && (
          <p className="small muted line"><span className="grow">{t(fixed.kind === "fixed" ? "Joined to {0}" : "Moves on {0}", assembly.instances.find((i) => i.id === fixed.parent)?.name ?? "")}</span>
            <button className="link" onClick={() => run({ do: "delete_joint", assembly: assembly.id, joint: fixed.id })}>{t("Release")}</button></p>
        )}
        <NewJoint assembly={assembly} instance={instance} has={!!fixed} />
        <div className="line">
          {made && <button className="soft" title={made.name} onClick={() => changeNumbers(made.name, made.id, made.make!)}><Icon name="gear" />{t("Change the numbers")}</button>}
        </div>
      </section>
      <Who ids={[instance.id, ...(part ? [part.id] : []), ...(fixed ? [fixed.id] : [])]} />
      {part && <PartPanel part={part} path={path} />}
      {component && (
        <>
          {source.type === "component" && (component.shape?.kind === "tube" || component.shape?.kind === "hex_shaft") && (
            <section><Row name={t("Length")}><Num value={source.length ?? 300} unit="mm" min={1} onChange={(v) => v && put({ source: { ...source, length: v } })} /></Row></section>
          )}
          {full && <ElectricalPanel instance={instance} can={component.specs.canDevice === true} put={put} />}
          <ComponentCard c={component} placed />
        </>
      )}
      {source.type === "component" && !component && <p className="err pad">{t("This component is not in the library of this computer: {0}", source.key)}</p>}
    </>
  );
}

/** What a person does most with an item; the rest is in the menu of the last button, which is the one of the right mouse button */
function Acts() {
  const tool = useStore((x) => x.tool);
  const all = commands();
  const button = (id: string, icon: string, name: string) => {
    const c = all.find((x) => x.id === id)!;
    return <button key={id} className={id === "delete" ? "danger" : ""} title={`${c.name}${c.key ? ` (${c.key})` : ""}`} aria-label={name} aria-pressed={tool === id} disabled={c.off} onClick={c.run}><Icon name={icon} size={17} /><small>{name}</small></button>;
  };
  const more = (e: React.MouseEvent) => openMenu(e, [...itemEntries(), null, ...["screws", "linked", "detach", "turn", "tilt"].flatMap((id): Entry[] => {
    const c = commands().find((x) => x.id === id)!;
    return [{ name: c.name, icon: "", key: c.key, off: c.off, run: c.run }];
  })]);
  return (
    <div className="acts-row">
      {button("move", "move", t("Move"))}{button("rotate", "rotate", t("Turn"))}{button("mate", "mate", t("Join"))}{button("duplicate", "copy", t("Copy"))}{button("delete", "trash", t("Delete"))}
      <button aria-label={t("More")} title={t("More")} onClick={more}><Icon name="more" size={17} /><small>{t("More")}</small></button>
    </div>
  );
}

function ElectricalPanel({ instance, can, put }: { instance: Instance; can: boolean; put: (i: Partial<Instance>) => void }) {
  const e = instance.electrical ?? {};
  const field = (key: "can_id" | "channel" | "breaker_a" | "wire_awg", max: number) => (
    <Num value={e[key]} empty whole min={0} max={max} onChange={(v) => {
      const next = { ...e, [key]: v ?? undefined };
      put({ electrical: next });
    }} />
  );
  return (
    <section>
      <h3>{t("Electrical")}</h3>
      {can && <Row name="CAN ID">{field("can_id", 62)}</Row>}
      <Row name={t("Power channel")}>{field("channel", 40)}</Row>
    </section>
  );
}

/** The vector before a turn by the quaternion */
function turnBack([x, y, z, w]: Transform["rotation"], v: V3): V3 {
  const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
  const q: V3 = [-x, -y, -z];
  const twice = cross(q, v).map((c) => 2 * c) as V3;
  const more = cross(q, twice);
  return v.map((c, i) => c + w * twice[i]! + more[i]!) as V3;
}

function NewJoint({ assembly, instance, has }: { assembly: Assembly; instance: Instance; has: boolean }) {
  const picks = useStore((x) => x.picks);
  if (has || assembly.instances.length < 2) return null;
  const others = assembly.instances.filter((i) => i.id !== instance.id);
  const make = (kind: Joint["kind"], parent: string) => {
    // The axis goes through the place of the instance, in the coordinates of the parent
    const place = (i: Instance) => s.scene.places[i.id] ?? i.transform;
    const p = place(assembly.instances.find((i) => i.id === parent)!);
    const origin = turnBack(p.rotation, place(instance).at.map((v, i) => v - p.at[i]!) as V3);
    run({ do: "put_joint", assembly: assembly.id, joint: {
      name: kind === "fixed" ? "Fixed" : instance.name, kind, parent, child: instance.id, axis: [0, 0, 1],
      origin, ...(kind !== "fixed" && { limits: kind === "slider" ? [0, 300] : [0, 90] }),
    } });
  };
  return (
    <details>
      <summary>{t("Join to another item")}</summary>
      <JoinForm others={others} onJoin={make} hint={picks.length > 0} />
    </details>
  );
}

function JoinForm({ others, onJoin }: { others: Instance[]; onJoin: (kind: Joint["kind"], parent: string) => void; hint: boolean }) {
  const [parent, setParent] = useState(others[0]!.id);
  const [kind, setKind] = useState<Joint["kind"]>("fixed");
  return (
    <>
      <Row name={t("To")}><Pick value={parent} onChange={setParent} options={others.map((i) => [i.id, i.name])} /></Row>
      <Row name={t("Kind")}><Pick value={kind} onChange={setKind} options={[["fixed", t("Fixed")], ["slider", t("Slider")], ["revolute", t("Turning")]]} /></Row>
      <button className="soft" onClick={() => onJoin(kind, parent)}>{t("Join")}</button>
    </>
  );
}

function JointPanel({ assembly, joint }: { assembly: Assembly; joint: Joint }) {
  const value = useStore((x) => x.values[joint.id] ?? joint.value);
  const put = (j: Partial<Joint>) => run({ do: "put_joint", assembly: assembly.id, joint: { ...joint, ...j } });
  const [low, high] = joint.limits ?? (joint.kind === "slider" ? [-500, 500] : [-180, 180]);
  const unit = joint.kind === "slider" ? "mm" : "deg";
  const name = (id: string) => assembly.instances.find((i) => i.id === id)?.name ?? "";
  // Joints that do not follow this one, also not through others
  const under = (j: Joint): boolean => j.id === joint.id || assembly.joints.some((x) => x.id === j.follows?.joint && under(x));
  const leaders = assembly.joints.filter((j) => j.kind !== "fixed" && !under(j));
  const show = (v: number) => {
    set({ values: { ...s.values, [joint.id]: v } });
    redraw();
  };
  return (
    <>
    <section>
      <Row name={t("Name")}><Text value={joint.name} onChange={(n) => put({ name: n })} /></Row>
      <p className="small muted">{name(joint.child)} → {name(joint.parent)}</p>
      {leaders.length > 0 && (
        <Row name={t("Moves with")}>
          <Pick value={joint.follows?.joint ?? ""} onChange={(id) => put({ follows: id ? { joint: id, ratio: joint.follows?.ratio ?? 1 } : undefined })} options={[["", t("itself")], ...leaders.map((j) => [j.id, j.name] as const)]} />
        </Row>
      )}
      {joint.follows ? <Row name={t("Ratio")}><Num value={joint.follows.ratio} onChange={(v) => v && put({ follows: { ...joint.follows!, ratio: v } })} /></Row> : (
        <>
          <Row name={t("Position")}><Num value={value} unit={unit} min={low} max={high} onChange={(v) => show(v ?? 0)} /></Row>
          <input type="range" aria-label={t("Position")} min={low} max={high} step={(high - low) / 200} value={value} onChange={(e) => show(+e.target.value)} />
          <div className="line">
            <button className="soft" onClick={() => {
              const { [joint.id]: _, ...rest } = s.values;
              set({ values: rest });
              put({ value });
            }}>{t("Keep this position")}</button>
            <button className="soft" onClick={() => show(joint.value)}>{t("Reset")}</button>
          </div>
          <Row name={t("From")}><Num value={joint.limits?.[0]} unit={unit} empty max={0} onChange={(v) => put({ limits: v === null ? undefined : [v, high] })} /></Row>
          <Row name={t("To")}><Num value={joint.limits?.[1]} unit={unit} empty min={0} onChange={(v) => put({ limits: v === null ? undefined : [low, v] })} /></Row>
        </>
      )}
      <Axis name={t("Axis")} value={joint.axis} onChange={(axis) => put({ axis })} />
      <Point name={t("Point on the axis")} value={joint.origin} onChange={(origin) => put({ origin })} />
      <button className="soft danger" onClick={() => (set({ joint: null }), run({ do: "delete_joint", assembly: assembly.id, joint: joint.id }))}>{t("Delete joint")}</button>
    </section>
    <Who ids={[joint.id]} />
    </>
  );
}

// ---- part ------------------------------------------------------------------------------------------------------------

const NEW = ["extrude", "hole", "box", "cylinder", "tube", "revolve", "fillet", "chamfer", "linear_pattern", "circular_pattern", "mirror", "gear", "pulley", "sprocket", "hex_shaft", "text"];

type Bend = { height_mm: number; stress_mpa: number; deflection_mm: number; safety: number };

/** Bending of a part that starts as a tube, a bar or a shaft */
function Strength({ part }: { part: Part }) {
  const [force, setForce] = useState(100);
  const [support, setSupport] = useState<"one_end" | "both_ends">("one_end");
  const [result, setResult] = useState<Bend[] | string>([]);
  useEffect(() => {
    let live = true;
    call<Bend[]>("strength", { part: part.id, force_n: force, support }).then((r) => live && setResult(r), (e) => live && setResult(error(String(e.message ?? e))));
    return () => void (live = false);
  }, [part, force, support]);
  return (
    <details>
      <summary>{t("Strength")}</summary>
      <Row name={t("Force")}><Num value={force} unit="N" min={0.1} onChange={(v) => v && setForce(v)} /></Row>
      <Row name={t("Held")}><Pick value={support} onChange={setSupport} options={[["one_end", t("at one end, force at the other")], ["both_ends", t("at both ends, force in the middle")]]} /></Row>
      {typeof result === "string" ? <p className="warn small">{result}</p> : (
        <table>
          <thead><tr><th>{t("Force along")}</th><th>{t("Stress")}</th><th>{t("Bends")}</th><th>{t("Safety")}</th></tr></thead>
          <tbody>{result.map((r, i) => <tr key={i}><td className="num">{number(r.height_mm)} mm</td><td className="num">{number(r.stress_mpa)} MPa</td><td className="num">{number(r.deflection_mm, 2)} mm</td><td className={`num ${r.safety < 1 ? "err" : r.safety < 2 ? "warn" : ""}`}>{number(r.safety)}×</td></tr>)}</tbody>
        </table>
      )}
      <p className="small muted">{t("Without the weight of the part, holes and walls that are pushed in.")}</p>
    </details>
  );
}

function PartPanel({ part, path }: { part: Part; path: string[] }) {
  const full = useStore((x) => !!x.settings?.full);
  const feature = useStore((x) => x.feature);
  const bodies = useStore((x) => x.bodies);
  const scene = useStore((x) => x.scene);
  const analysis = useStore((x) => x.analysis);
  const leaf = leavesUnder(path)[0] ?? -1;
  const body = bodies && bodyOf(leaf);
  const shape = scene.shapes[scene.leaves[leaf]?.shape ?? -1];
  const broken = body?.error ? (body.step === null || body.step === undefined ? "" : shape?.features[body.step]) : undefined;
  const put = (p: Partial<Part>) => run({ do: "put_part", part: { ...part, ...p } });
  const add = async (type: string) => {
    const pick = s.picks.find((p) => p.leaf === leaf);
    const edges = s.edges.map((e) => edgeOf(leaf, e)!.middle);
    const f = make(type, part, body?.solid, pick && faceOf(pick), edges);
    f.name = t(f.name);
    if (await run({ do: "put_feature", part: part.id, feature: f })) {
      set({ feature: f.id, tool: s.tool === "edges" ? "select" : s.tool });
      if (type === "extrude" || type === "revolve") set({ sketch: { part: part.id, feature: f.id } });
      mark();
    }
  };
  const open = part.features.find((f) => f.id === feature);
  const line = analysis?.bom.find((l) => l.made && l.name === part.name);
  const material = MATERIALS.find((m) => m.key === part.material);
  return (
    <section>
      <h3>{t("Part")}</h3>
      <Row name={t("Material")}>
        <Pick value={part.material} onChange={(m) => put({ material: m })} options={[["", t("not chosen")], ...MATERIALS.map((m) => [m.key, m.name] as const)]} />
      </Row>
      <Row name={t("Mass")}><Num value={part.mass_kg ?? line?.mass_kg} unit="kg" min={0.0001} empty onChange={(v) => put({ mass_kg: v ?? undefined })} /></Row>
      <Row name={t("Colour")}><input type="color" key={`${part.id}${part.color}${part.material}`} defaultValue={part.color ?? material?.color ?? "#a7adb5"} aria-label={t("Colour")} onBlur={(e) => e.target.value !== (part.color ?? material?.color) && put({ color: e.target.value })} /></Row>
      {body?.solid && body.solid.bodies > 1 && <p className="warn small">{t("The part has {0} separate bodies.", body.solid.bodies)}</p>}
      {["tube", "box", "cylinder", "hex_shaft"].includes(part.features.find((f) => f.enabled !== false)?.type ?? "") && <Strength part={part} />}
      {body?.solid && <PlateStrength part={part} />}
      {body?.solid && <button className="soft wide" onClick={() => set({ side: "lighten" })}><Icon name="lighten" />{t("Make lighter")}</button>}
      <details open={part.features.length < 8 || !!open || broken !== undefined}><summary>{t("Steps")} ({part.features.length})</summary>
      <ol className="features">
        {part.features.map((f) => (
          <li key={f.id} className={`${f.enabled === false ? "faint" : ""}${broken === f.id ? " broken" : ""}`} aria-current={feature === f.id || undefined}>
            <button className="name" onClick={() => set({ feature: feature === f.id ? null : f.id })} onContextMenu={(e) => openMenu(e, [{ name: t("Change"), icon: "gear", run: () => set({ feature: f.id }) }, { name: f.enabled === false ? t("Switch on") : t("Switch off"), icon: "eye", run: () => run({ do: "put_feature", part: part.id, feature: { ...f, enabled: f.enabled === false } }) }, null, { name: t("Delete"), icon: "trash", danger: true, run: () => run({ do: "delete_feature", part: part.id, feature: f.id }) }], f.name)} title={broken === f.id ? body!.error : undefined}>
              <span className="cut">{f.name}</span><small>{t(KINDS[f.type]?.name ?? f.type)}</small>
            </button>
            <button className="icon" title={f.enabled === false ? t("Switch on") : t("Switch off")} onClick={() => run({ do: "put_feature", part: part.id, feature: { ...f, enabled: f.enabled === false } })}><Icon name={f.enabled === false ? "off" : "eye"} size={14} /></button>
            <button className="icon" title={t("Delete")} onClick={() => run({ do: "delete_feature", part: part.id, feature: f.id })}><Icon name="trash" size={14} /></button>
          </li>
        ))}
      </ol>
      </details>
      {broken !== undefined && <p className="err small">{error(body!.error!)}</p>}
      {open && <FeatureForm key={open.id} part={part} feature={open} leaf={leaf} />}
      <details open={full}><summary>{t("Add a step")}</summary>
      <p className="small muted">{t("Click a face first to put the step on it.")}</p>
      <div className="grid">{NEW.map((type) => <button key={type} className="soft step" onClick={() => add(type)}><Icon name={type} size={15} />{t(KINDS[type]!.name)}</button>)}</div>
      </details>
    </section>
  );
}

function FeatureForm({ part, feature, leaf }: { part: Part; feature: Feature; leaf: number }) {
  const save = (f: Feature) => run({ do: "put_feature", part: part.id, feature: f });
  const put = (at: string, value: unknown) => save(write(feature, at, value));
  const spec = KINDS[feature.type];
  if (!spec) return null;
  return (
    <div className="form">
      <Row name={t("Name")}><Text value={feature.name} onChange={(name) => save({ ...feature, name })} /></Row>
      {feature.type === "step" && <p className="small muted">{feature.file_name}</p>}
      {spec.fields.map((f) => <Field key={f.at} f={f} part={part} feature={feature} leaf={leaf} put={put} />)}
    </div>
  );
}

function Field({ f, part, feature, leaf, put }: { f: FieldSpec; part: Part; feature: Feature; leaf: number; put: (at: string, v: unknown) => void }) {
  const value = read(feature, f.at);
  const picks = useStore((x) => x.picks);
  const edges = useStore((x) => x.edges);
  const tool = useStore((x) => x.tool);
  const name = t(f.name);
  switch (f.kind) {
    case "mm": case "deg": case "count": case "plain":
      return (
        <Row name={name}>
          <Num label={name} value={value} min={f.min} max={f.max} empty={f.empty} whole={f.kind === "count"} unit={f.kind === "mm" ? "mm" : f.kind === "deg" ? "deg" : undefined} onChange={(v) => put(f.at, v)} />
        </Row>
      );
    case "text": return <Row name={name}><Text label={name} value={value} onChange={(v) => put(f.at, v)} /></Row>;
    case "choice": return <Row name={name}><Pick label={name} value={value} onChange={(v) => put(f.at, v)} options={f.options.map(([k, n]) => [k, t(n)] as const)} /></Row>;
    case "flag": return <Check value={!!value} onChange={(v) => put(f.at, v)}>{name}</Check>;
    case "mode": return <Row name={name}><Pick value={value ?? "add"} onChange={(v) => put(f.at, v)} options={[["add", t("Add")], ["cut", t("Cut")], ["intersect", t("Common part")]]} /></Row>;
    case "bore": return (
      <Row name={name}>
        <Pick label={name} value={value?.shape ?? "none"} onChange={(v) => put(f.at, v === "none" ? { shape: "none" } : v === "hex" ? { shape: "hex", across_flats: 12.7 } : { shape: "round", diameter: 8 })} options={[["none", t("None")], ["round", t("Round")], ["hex", t("Hex")]]} />
        {value?.shape === "round" && <Num label={t("Diameter")} value={value.diameter} unit="mm" min={0.01} onChange={(v) => put(f.at, { shape: "round", diameter: v })} />}
        {value?.shape === "hex" && <Num label={t("Across flats")} value={value.across_flats} unit="mm" min={0.01} onChange={(v) => put(f.at, { shape: "hex", across_flats: v })} />}
      </Row>
    );
    case "axis": return <Axis name={name} value={value} onChange={(v) => put(f.at, v)} />;
    case "point": return <Point name={name} value={value ?? [0, 0, 0]} onChange={(v) => put(f.at, v)} />;
    case "step": return (
      <Row name={name}><Pick value={value} onChange={(v) => put(f.at, v)} options={part.features.slice(0, part.features.findIndex((x) => x.id === feature.id)).map((x) => [x.id, x.name])} /></Row>
    );
    case "sketch": return <Row name={name}><button className="soft" onClick={() => set({ sketch: { part: part.id, feature: feature.id } })}><Icon name="sketch" />{t("Edit sketch")}</button></Row>;
    case "holes": return (
      <div className="holes">
        <span className="muted">{name}</span>
        {(value as [number, number][]).map((p, i) => (
          <div key={i} className="line">
            {[0, 1].map((k) => <Num key={k} label={`${"XY"[k]} ${i + 1}`} value={p[k]} unit="mm" onChange={(v) => put(`${f.at}.${i}.${k}`, v ?? 0)} />)}
            <button className="icon" disabled={value.length < 2} aria-label={t("Delete")} onClick={() => put(f.at, value.filter((_: unknown, j: number) => j !== i))}><Icon name="x" size={13} /></button>
          </div>
        ))}
        <button className="soft" onClick={() => put(f.at, [...value, [value.at(-1)[0] + 12.7, value.at(-1)[1]]])}>{t("Add a hole")}</button>
      </div>
    );
    case "edges": return (
      <>
        <Row name={name}>
          <Pick
            label={name} value={value.type === "parallel" ? `parallel ${value.direction.findIndex((v: number) => v)}` : value.type}
            onChange={(v) => put(f.at, v === "all" ? { type: "all" } : v === "near" ? { type: "near", points: edges.map((e) => edgeOf(leaf, e)!.middle) } : { type: "parallel", direction: [0, 1, 2].map((i) => +(i === +v.at(-1)!)) })}
            options={[["all", t("All edges")], ["parallel 0", t("Along {0}", "X")], ["parallel 1", t("Along {0}", "Y")], ["parallel 2", t("Along {0}", "Z")], ...(value.type === "near" || edges.length ? [["near", t("{0} chosen edges", value.type === "near" ? value.points.length : edges.length)] as const] : [])]}
          />
        </Row>
        <div className="line">
          <button className="soft" aria-pressed={tool === "edges"} onClick={() => (set({ tool: tool === "edges" ? "select" : "edges" }), mark())}>{t("Choose edges")}</button>
          {edges.length > 0 && <button className="main" onClick={() => put(f.at, { type: "near", points: edges.map((e) => edgeOf(leaf, e)!.middle) })}>{t("Use {0} edges", edges.length)}</button>}
        </div>
        <p className="small muted">{t("Edges are chosen on the shape as it is before this step.")}</p>
      </>
    );
    case "frame": {
      const frame: Frame = value ?? BASE;
      const pick = picks.find((p) => p.leaf === leaf);
      const face = pick && faceOf(pick);
      return (
        <>
          <Point name={name} value={frame.origin} onChange={(origin) => put(f.at, { ...frame, origin })} />
          <Axis name={t("Normal")} value={frame.z} onChange={(z) => put(f.at, { ...frame, z, x: Math.abs(z[0]) > 0.9 ? [0, 1, 0] : [1, 0, 0] })} />
          <button className="soft" disabled={!face || face.surface === "other"} onClick={() => face && put(f.at, onFace(face))}>{t("Use the chosen face")}</button>
        </>
      );
    }
  }
}

function Point({ name, value, onChange }: { name: string; value: V3; onChange: (v: V3) => void }) {
  return (
    <div className="three">
      <span className="muted">{name}</span>
      {(["X", "Y", "Z"] as const).map((n, i) => (
        <label key={n}><span>{n}</span><Num label={`${name} ${n}`} value={value[i]} unit="mm" onChange={(v) => onChange(value.map((x, k) => (k === i ? (v ?? 0) : x)) as V3)} /></label>
      ))}
    </div>
  );
}

const AXES: [string, V3][] = [["+X", [1, 0, 0]], ["−X", [-1, 0, 0]], ["+Y", [0, 1, 0]], ["−Y", [0, -1, 0]], ["+Z", [0, 0, 1]], ["−Z", [0, 0, -1]]];

function Axis({ name, value, onChange }: { name: string; value: V3; onChange: (v: V3) => void }) {
  const known = AXES.find(([, a]) => a.every((x, i) => Math.abs(x - value[i]!) < 1e-9))?.[0] ?? "";
  return (
    <Row name={name}>
      <Pick label={name} value={known} onChange={(k) => onChange(AXES.find(([n]) => n === k)![1])} options={[...(known ? [] : [["", value.map((v) => number(v, 3)).join(", ")] as const]), ...AXES.map(([n]) => [n, n] as const)]} />
    </Row>
  );
}
