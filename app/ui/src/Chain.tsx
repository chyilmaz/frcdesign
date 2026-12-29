/** Closed chains, for example a linkage with four bars: the connection that closes them, and the joints that they move */
import { useEffect, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { unitOf } from "./moves";
import { Icon, Pick, Row } from "./parts";
import { attempt, run, s, useStore } from "./store";
import type { Assembly, Instance, Joint, Loop, V3 } from "./types";

type Axis = { origin: V3; axis: V3; size: number };

/** For an item that a joint already holds: another connection closes a chain */
export function CloseChain({ assembly, instance, path }: { assembly: Assembly; instance: Instance; path: string[] }) {
  const others = assembly.instances.filter((i) => i.id !== instance.id);
  const [to, setTo] = useState(others[0]?.id ?? "");
  const [axes, setAxes] = useState<Axis[] | null>(null);
  const [which, setWhich] = useState("0");
  useEffect(() => setAxes(null), [instance.id, to]);
  const mine = (assembly.loops ?? []).filter((l) => l.parent === instance.id || l.child === instance.id);
  const name = (id: string) => assembly.instances.find((i) => i.id === id)?.name ?? "";
  const find = async () => {
    const r = await attempt(() => call<{ axes: Axis[] }>("shared_axes", { a: [...path.slice(0, -1), to], b: path }));
    (setAxes(r?.axes ?? null), setWhich("0"));
  };
  const close = () => {
    const a = axes![+which]!;
    void run({ do: "put_loop", assembly: assembly.id, chain: { name: `${instance.name} – ${name(to)}`, kind: "revolute", parent: to, child: instance.id, origin: a.origin, axis: a.axis } });
  };
  return (
    <>
      {mine.map((l) => (
        <p key={l.id} className="small muted line"><span className="grow">{t("Closes a chain with {0}", name(l.parent === instance.id ? l.child : l.parent))}</span>
          <button className="link" onClick={() => void run({ do: "delete_loop", assembly: assembly.id, chain: l.id })}>{t("Open the chain")}</button></p>
      ))}
      {others.length > 1 && assembly.joints.some((j) => j.kind !== "fixed") && (
        <details>
          <summary>{t("Close a chain")}</summary>
          <p className="small muted">{t("A second connection makes a linkage, for example with four bars.")}</p>
          <Row name={t("To")}><Pick value={to} onChange={setTo} options={others.map((i) => [i.id, i.name])} /></Row>
          {!axes && <button className="soft" onClick={() => void find()}><Icon name="search" />{t("Find a common hole")}</button>}
          {axes && !axes.length && <p className="small warn">{t("The two items have no holes or shafts on one line.")}</p>}
          {!!axes?.length && (
            <>
              <Row name={t("Turns about")}><Pick value={which} onChange={setWhich} options={axes.map((a, i) => [String(i), `Ø ${number(a.size, 1)} mm (${a.origin.map((v) => number(v, 0)).join(", ")})`] as const)} /></Row>
              <button className="soft" onClick={close}>{t("Close the chain")}</button>
            </>
          )}
        </details>
      )}
    </>
  );
}

export const chainOf = (assembly: Assembly, joint: string) => assembly.loops?.find((l) => l.sets.includes(joint));

/** Instead of the position of a joint that a chain moves */
export function MovedByChain({ assembly, joint, chain }: { assembly: Assembly; joint: Joint; chain: Loop }) {
  const [value, setValue] = useState<number | null>(null);
  const [values, revision] = [useStore((x) => x.values), useStore((x) => x.state?.revision)];
  useEffect(() => {
    let mine = true;
    call<{ values: Record<string, number> }>("joint_values", { values: s.values }).then((r) => mine && setValue(r.values[joint.id] ?? null), () => {});
    return () => void (mine = false);
  }, [values, revision, joint.id]);
  return (
    <>
      <p className="small muted">{t("The closed chain “{0}” moves this joint.", chain.name)}</p>
      <Row name={t("Position")}><output>{value === null ? "" : `${number(value, 2)} ${unitOf(joint)}`}</output></Row>
      <button className="soft" onClick={() => void run({ do: "put_loop", assembly: assembly.id, chain, drive: joint.id })}>{t("Move the chain with this joint")}</button>
    </>
  );
}
