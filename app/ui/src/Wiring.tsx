/** Wiring tab, the wires in the picture and the automatic wiring */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { openMenu } from "./Menu";
import { Check, Dialog, Icon, Num, Pick, Text } from "./parts";
import { attempt, mark, pathOf, run, s, select, set, useStore, viewport } from "./store";
import type { Device, Proposal, Wire, WireKind, WirePlaces } from "./types";
import { COLORS } from "./wires";

/** Texts of the checks in `wiring/check.rs` */
export const WIRE_FINDINGS: Record<string, string> = {
  wire_no_breaker: "Power wire without a breaker", channel_unknown: "The power distribution does not have this channel", breaker_channel: "The channel is too small for this breaker",
  channel_switched: "The robot controller and the radio must not be on a channel that can be switched off", main_wire: "Main wire: 6 AWG or thicker",
  wire_loss: "Wires that lose more than 5 % at the current of the breaker; this is advice", wire_no_route: "No free way for a wire; its length is an estimate",
  wire_pinched: "A moving part touches the wire", device_missing: "Devices that the robot still needs", can_not_connected: "CAN device without a CAN wire",
  can_branch: "CAN goes in more than two directions here; it must be one line", can_end_open: "The last CAN device needs a resistor of 120 Ω", can_too_long: "CAN bus is too long for 1 Mbit/s",
};
const KINDS: Record<WireKind, string> = { power: "Power", positive: "Main plus", negative: "Main minus", phase: "Motor phases", can: "CAN", signal: "Signal", network: "Network, USB" };
const NOTES: Record<string, string> = {
  rule_year: "This season has no wire sizes yet, so the ones of {1} are used.", module_motor_unknown: "Modules without a known motor: choose it in the drivetrain.",
  controller_unused: "Motor controllers without a motor: {0}", no_channel: "No free power channel for {0} devices.", panel_numbers: "Compare the channel numbers with your power distribution; its maker shows none.",
  can_end_open: "The last CAN device needs a resistor of 120 Ω.", canivore_unused: "Write the name of the CAN bus at the devices that belong to the CANivore.",
};
const ROLES: Record<string, string> = {
  battery: "Battery", main_breaker: "Main breaker", distribution: "Power distribution", controller: "Robot controller", radio: "Radio", signal_light: "Robot signal light",
  motor_controller: "Motor controller", can_bridge: "CAN bus adapter",
};

let [shown, busy, again] = [true, false, false];

/** Reads the wires for the joints as they are now. While one answer is on the way, only one more request waits. */
export async function showWires() {
  const view = viewport.view;
  if (!view) return;
  if (busy) return void (again = true);
  busy = true;
  try {
    const wires = s.state?.document.wires ?? [];
    const data = wires.length && !s.preview ? await call<WirePlaces>("wires", { values: s.values }).catch(() => null) : null;
    view.wires.load(data, wires);
    view.wires.show(shown);
    view.changed();
  } finally {
    busy = false;
    if (again) ((again = false), void showWires());
  }
}

/** The wires in the picture; with a value it switches them on or off */
export function wiresShown(on?: boolean): boolean {
  if (on !== undefined) (shown = on, viewport.view?.wires.show(on), viewport.view?.changed());
  return shown;
}

export function selectWire(id: string | null) {
  select(null);
  // The open list stays the place for it; otherwise the short one in the right column
  set({ wire: id, ...(s.panel && s.tab === "wiring" ? {} : { side: "wire" }) });
  mark();
}

/** The wires for the right column: one button that makes them, and what is there */
export function WirePanel() {
  const d = useStore((x) => x.state!.document);
  const chosen = useStore((x) => x.wire);
  const lengths = useStore((x) => x.analysis?.wires);
  const findings = useStore((x) => x.analysis?.findings);
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const [on, setOn] = useState(shown);
  const [wait, setWait] = useState(false);
  const row = useRef<HTMLButtonElement>(null);
  useEffect(() => void row.current?.scrollIntoView({ block: "nearest" }), [chosen]);
  const propose = async () => {
    setWait(true);
    await attempt(async () => setProposal((await call<{ proposal: Proposal }>("wires_propose")).proposal));
    setWait(false);
  };
  const bad = findings?.filter((f) => f.level === "error" && f.code in WIRE_FINDINGS) ?? [];
  return (
    <section className="cables">
      <button className="main wide" disabled={wait} onClick={propose}>{wait ? <i className="busy" /> : <Icon name="wand" />}{t("Wire automatically")}</button>
      {!d.wires.length && <p className="muted small">{t("Place the battery, the power distribution, the robot controller and the motors. Then the program can propose all wires.")}</p>}
      {bad.map((f, i) => <p key={i} className="finding err"><b>{t(WIRE_FINDINGS[f.code]!)}</b>{f.detail && <span className="muted">{f.detail}</span>}</p>)}
      {d.wires.length > 0 && <Check value={on} onChange={(v) => setOn(wiresShown(v))}>{t("Show wires")}</Check>}
      {(Object.keys(KINDS) as WireKind[]).map((k) => [k, d.wires.filter((w) => (w.kind ?? "power") === k)] as const).filter(([, l]) => l.length).map(([k, list]) => (
        <details key={k} open={list.some((w) => w.id === chosen) || undefined}>
          <summary><Swatch kind={k} /> {t(KINDS[k])} ({list.length})</summary>
          {list.map((w) => {
            const l = lengths?.find((x) => x.wire === w.id);
            return <button key={w.id} ref={chosen === w.id ? row : undefined} data-wire={w.id} aria-selected={chosen === w.id} className="wire" onClick={() => selectWire(w.id)} onContextMenu={(e) => openMenu(e, [{ name: t("Delete"), icon: "trash", danger: true, run: () => void run({ do: "delete", ids: [w.id] }) }], w.name)}><span className="cut grow">{w.name}</span><small className="muted">{[w.awg && `AWG ${w.awg}`, l && `${number(l.length_mm / 1000, 2)} m`].filter(Boolean).join(" · ")}</small></button>;
          })}
        </details>
      ))}
      <div className="foot"><button className="soft grow" onClick={() => set({ tab: "wiring" })}>{t("All values as a table")}</button></div>
      {proposal && <ProposalDialog p={proposal} onClose={() => setProposal(null)} />}
    </section>
  );
}

export function Wiring() {
  const d = useStore((x) => x.state!.document);
  const library = useStore((x) => x.library);
  const chosen = useStore((x) => x.wire);
  const lengths = useStore((x) => x.analysis?.wires);
  const copper = useStore((x) => x.analysis?.mass.wires_kg);
  const [proposal, setProposal] = useState<Proposal | null>(null);
  const row = useRef<HTMLTableRowElement>(null);
  useEffect(() => void row.current?.scrollIntoView({ block: "nearest" }), [chosen]);
  const all = d.assemblies.flatMap((a) => a.instances.filter((i) => i.source.type === "component").map((i) => ({ a, i, c: library.get((i.source as { key: string }).key) })));
  const devices = all.filter(({ c }) => c?.specs.canDevice === true);
  const electric = all.filter(({ c }) => c && ["motor", "motor_controller", "sensor", "electronics", "power", "pneumatics", "swerve_module"].includes(c.category));
  // A wire that a person changed belongs to the person
  const put = (w: Partial<Wire>, old?: Wire) => run({ do: "put_wire", wire: { ...old, ...w, auto: undefined } });
  const number_ = () => {
    // Free numbers in the order of the tree; numbers that exist stay
    const used = new Set(devices.map(({ i }) => i.electrical?.can_id));
    let n = 1;
    const commands = devices.filter(({ i }) => i.electrical?.can_id === undefined).map(({ a, i }) => {
      while (used.has(n)) n++;
      used.add(n);
      return { do: "put_instance", assembly: a.id, instance: { ...i, electrical: { ...i.electrical, can_id: n } } };
    });
    if (commands.length) run({ do: "batch", label: t("Give CAN IDs"), commands });
  };
  const propose = () => attempt(async () => setProposal((await call<{ proposal: Proposal; found: Device[] }>("wires_propose")).proposal));
  const total = new Map<number, number>();
  for (const w of d.wires) {
    const found = lengths?.find((l) => l.wire === w.id);
    if (w.awg && found) total.set(w.awg, (total.get(w.awg) ?? 0) + found.length_mm / 1000);
  }
  const names = electric.map(({ i }) => [i.id, i.name] as const);
  // A part of the team can be a device too, and the list must show it
  const options = (id: string) => (names.some(([n]) => n === id) ? names : [...names, [id, d.assemblies.flatMap((a) => a.instances).find((i) => i.id === id)?.name ?? "?"] as const]);
  const hint = (id: string) => {
    const l = lengths?.find((x) => x.wire === id);
    if (!l || l.given) return undefined;
    if (!l.routed) return t("Estimated along the frame, for the longest position. Write the measured length here.");
    return t("Length of the way in the drawing, 5 % more and 50 mm for each end.") + (l.estimated_end ? ` ${t("One end is only at the nearest side of the device.")}` : "");
  };
  return (
    <div className="columns">
      <div>
        <div className="line"><h4 className="grow">{t("CAN devices")}</h4><button className="soft" disabled={!devices.some(({ i }) => i.electrical?.can_id === undefined)} onClick={number_}>{t("Give missing IDs")}</button></div>
        <table>
          <tbody>
            {devices.map(({ a, i, c }) => (
              <tr key={i.id}>
                <td><button className="link" onClick={() => select(pathOf(i.id))}>{i.name}</button></td><td className="muted">{c!.name}</td>
                <td><Num label="CAN ID" value={i.electrical?.can_id} whole empty min={0} max={62} onChange={(v) => run({ do: "put_instance", assembly: a.id, instance: { ...i, electrical: { ...i.electrical, can_id: v ?? undefined } } })} /></td>
              </tr>
            ))}
          </tbody>
        </table>
        {!devices.length && <p className="hint">{t("Place motor controllers or sensors from the library.")}</p>}
      </div>
      <div>
        <div className="line"><h4 className="grow">{t("Wires")}</h4>
          <button className="main" onClick={propose}>{t("Wire automatically")}</button>
          <button className="soft" disabled={names.length < 2} onClick={() => put({ name: t("Wire {0}", d.wires.length + 1), from: { instance: names[0]![0], port: "" }, to: { instance: names[1]![0], port: "" }, breaker_a: 40, awg: 12 })}>{t("Add a wire")}</button></div>
        <table className="wires">
          {d.wires.length > 0 && <thead><tr><th /><th>{t("Name")}</th><th>{t("Kind")}</th><th>{t("From")}</th><th>{t("To")}</th><th>{t("Channel")}</th><th>{t("Breaker")}</th><th>AWG</th><th>{t("Length")}</th><th>{t("Loss")}</th><th /></tr></thead>}
          <tbody>
            {d.wires.map((w) => {
              const l = lengths?.find((x) => x.wire === w.id);
              const kind = w.kind ?? "power";
              return (
              <tr key={w.id} ref={chosen === w.id ? row : undefined} data-wire={w.id} aria-selected={chosen === w.id} onClick={() => chosen !== w.id && selectWire(w.id)}>
                <td><Swatch kind={kind} /></td>
                <td><Text value={w.name} onChange={(name) => put({ name }, w)} /></td>
                <td><Pick label={t("Kind")} value={kind} onChange={(k) => put({ kind: k }, w)} options={(Object.keys(KINDS) as WireKind[]).map((k) => [k, t(KINDS[k])] as const)} /></td>
                <td><Pick label={t("From")} value={w.from.instance} onChange={(instance) => put({ from: { instance, port: "" } }, w)} options={options(w.from.instance)} /></td>
                <td><Pick label={t("To")} value={w.to.instance} onChange={(instance) => put({ to: { instance, port: "" } }, w)} options={options(w.to.instance)} /></td>
                <td className="narrow">{kind === "power" && <Num label={t("Channel")} value={w.channel} whole empty min={0} max={40} onChange={(v) => put({ channel: v ?? undefined }, w)} />}</td>
                <td className="narrow">{["power", "positive", "negative"].includes(kind) && <Num label={t("Breaker")} value={w.breaker_a} unit="A" empty min={1} max={200} onChange={(v) => put({ breaker_a: v ?? undefined }, w)} />}</td>
                <td className="narrow"><Num label="AWG" value={w.awg} whole empty min={1} max={30} onChange={(v) => put({ awg: v ?? undefined }, w)} /></td>
                <td title={hint(w.id)}>
                  <Num label={t("Length")} value={l && Math.round(l.length_mm)} unit={l && !l.given && !l.routed ? "≈ mm" : "mm"} empty min={1} onChange={(v) => put({ length_mm: v ?? undefined }, w)} />{l?.moves && <span className="warn"> {t("moves")}</span>}
                </td>
                <td className="num">{l && l.loss_v !== null && `${number(l.loss_v, 2)} V`}</td>
                <td><button className="icon" aria-label={t("Delete")} onClick={(e) => (e.stopPropagation(), run({ do: "delete", ids: [w.id] }))}><Icon name="trash" size={14} /></button></td>
              </tr>
              );
            })}
          </tbody>
        </table>
        {!d.wires.length && <p className="hint">{t("Place the battery, the power distribution, the robot controller and the motors. Then the program can propose all wires.")}</p>}
        {total.size > 0 && <p className="small muted">{t("To buy, of each colour:")} {[...total].sort(([a], [b]) => a - b).map(([awg, m]) => `AWG ${awg}: ${number(m, 1)} m`).join(" · ")}. {!!copper && t("Copper: {0} kg.", number(copper, 2))} {t("Loss is at the current of the breaker, there and back.")}</p>}
      </div>
      {proposal && <ProposalDialog p={proposal} onClose={() => setProposal(null)} />}
    </div>
  );
}

const Swatch = ({ kind }: { kind: WireKind }) => <span className="swatch">{COLORS[kind].map((c) => <i key={c} style={{ background: `#${c.toString(16).padStart(6, "0")}` }} />)}</span>;

function ProposalDialog({ p, onClose }: { p: Proposal; onClose: () => void }) {
  const library = useStore((x) => x.library);
  const accept = async () => {
    onClose();
    if (await run(p.command!)) set({ wire: null });
  };
  const counts = (Object.keys(KINDS) as WireKind[]).map((k) => [k, p.wires.filter((w) => (w.kind ?? "power") === k).length] as const).filter(([, n]) => n);
  return (
    <Dialog title={t("Automatic wiring")} onClose={onClose} actions={
      p.command ? <button className="main" onClick={accept}>{p.new ? t("Add {0} wires", p.new) : t("Accept")}</button> : <button className="main" onClick={onClose}>{t("Close")}</button>
    }>
      <p>{p.command ? t("Found {0} electrical devices. The proposal has {1} wires.", p.devices, p.wires.length) : p.wires.length ? t("All wires are in the drawing already.") : t("No wires are possible yet.")}</p>
      {counts.length > 0 && <p className="line small">{counts.map(([k, n]) => <span key={k} className="line"><Swatch kind={k} />{t(KINDS[k])}: {n}</span>)}</p>}
      {p.removed > 0 && <p className="small">{t("{0} older automatic wires go away.", p.removed)}</p>}
      {p.kept_by_hand > 0 && <p className="small">{t("Your own {0} wires stay.", p.kept_by_hand)}</p>}
      {p.missing.length > 0 && (
        <><h4 className="warn">{t("Not in the drawing")}</h4>
          <ul className="small missing">{p.missing.map((m) => <li key={m.key}>{m.count > 1 && `${m.count} × `}{t(ROLES[m.role] ?? m.role)} <span className="muted">{t("for example {0}", library.get(m.key)?.name ?? m.key)}</span></li>)}</ul></>
      )}
      {p.notes.map((n) => <p key={n.code + n.detail} className="small muted">{t(NOTES[n.code] ?? n.code, n.items.length, n.detail)}</p>)}
      {p.wires.length > 0 && (
        <details><summary>{t("All wires")}</summary>
          <table className="small"><tbody>{p.wires.map((w) => (
            <tr key={w.id}><td><Swatch kind={w.kind ?? "power"} /></td><td>{w.name}</td><td className="num">{w.channel !== undefined && `${t("Channel")} ${w.channel}`}</td><td className="num">{w.breaker_a && `${w.breaker_a} A`}</td><td className="num">{w.awg && `AWG ${w.awg}`}</td></tr>
          ))}</tbody></table>
        </details>
      )}
    </Dialog>
  );
}
