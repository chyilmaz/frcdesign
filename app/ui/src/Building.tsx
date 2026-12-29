/** Builds the first robot item by item. The program shows the next place in blue, and an item that comes near goes there. */
import { useEffect, useRef, useState } from "react";
import { call, raw } from "./api";
import { drive } from "./Bottom";
import { tool } from "./commands";
import { mayLeave } from "./Dialogs";
import { number, t } from "./i18n";
import { Icon } from "./parts";
import { change, s, select, set, unpack, useStore, viewport } from "./store";

type State = {
  step: number; of: number; code: string; ready?: number; name?: string; component?: string | null; ghost?: { key: string; matrix: number[] };
  instance?: string | null; distance?: number | null; near?: boolean; perimeter?: boolean; mass?: number;
};

const STEPS: Record<string, { name: string; text: string; more?: string }> = {
  first_rail: { name: "The first tube", text: "A robot starts with its frame. This frame is made of aluminium tubes of 2 × 1 inch.", more: "The blue shape shows where the next item goes. The first one is put there for you." },
  second_rail: { name: "Move a tube", text: "The right rail goes to the other side. Take it, then pull one of the arrows until it is in the blue shape.", more: "Red is forward, green is left and blue is up. Near the place, the item goes there by itself." },
  front_rail: { name: "Close the front", text: "The front rail goes between the two sides, so all corners are flat." },
  back_rail: { name: "Turn a tube", text: "This rail has the wrong direction. Use “Rotate” and pull the blue ring by 90°.", more: "Then use “Move” if it is not in its place yet. The ring moves in steps, so exactly 90° is easy." },
  belly_pan: { name: "The belly pan", text: "A thin plate closes the frame from below and carries the electronics. It makes the frame much stiffer.", more: "Its corners are open, because the wheels go through them." },
  first_module: { name: "A swerve module", text: "The module drives and turns one wheel. Bought items like this one are in the “Library”.", more: "Each module has two motors, so the robot can drive in each direction and turn at the same time." },
  modules: { name: "Three more modules", text: "One module goes in each corner. Take them one after the other." },
  battery: { name: "The battery", text: "The battery is the heaviest single item. Low and near the middle, it keeps the robot from tipping over." },
  power: { name: "Power distribution", text: "Every motor gets its power from here through its own breaker. Short wires from the battery lose less voltage." },
  computer: { name: "The robot computer", text: "It runs the program of the robot. Keep it away from motors and where you can reach its connectors." },
};

export async function startBuilding() {
  if (!(await mayLeave())) return;
  if (await change("building_start")) (set({ dialog: null, lesson: false, tab: "checks" }), viewport.view?.fit());
}

export function Building() {
  const revision = useStore((x) => `${x.state!.project} ${x.state!.revision}`);
  const driving = useStore((x) => x.driving);
  const [state, setState] = useState<State | null>(null);
  const [closed, setClosed] = useState(false);
  const busy = useRef(false);
  const last = useRef<State | null>(null);

  useEffect(() => {
    let live = true;
    void (async () => {
      const now = await call<State | null>("building_state").catch(() => null);
      if (!live) return;
      setState(now);
      // Only when the person moved this item; after an undo the item stays where it is
      const moved = !!now?.near && last.current?.step === now.step && last.current.ready === now.ready;
      last.current = now;
      if (!now?.ghost) return viewport.view?.ghost(null);
      const body = unpack(await raw("body", { key: now.ghost.key }));
      if (live) viewport.view?.ghost(body.solid ? body : null, now.ghost.matrix);
      if (live && moved) void put(true);
    })();
    return () => void (live = false);
  }, [revision]);
  useEffect(() => () => viewport.view?.ghost(null), []);
  useEffect(() => { if (closed || driving) viewport.view?.ghost(null); }, [closed, driving]);

  const put = async (exact: boolean) => {
    if (busy.current) return;
    busy.current = true;
    const r = await change("building_put", { exact });
    busy.current = false;
    const id = (r as { touched?: string[] } | undefined)?.touched?.find((x) => s.scene.leaves.some((l) => l.path[0] === x));
    if (exact || !id) return select(null);
    select([id]);
    tool(state?.code === "back_rail" ? "rotate" : "move");
    viewport.view?.fit();
  };
  const test = async () => {
    if (!(await change("building_drive"))) return;
    const m = s.state!.document.mechanisms.find((x) => x.type === "drivetrain");
    if (m) await drive(true, m.id);
  };

  if (!state || closed || driving) return null;
  const text = STEPS[state.code];
  const close = <button className="icon" aria-label={t("Close")} onClick={() => setClosed(true)}><Icon name="x" size={13} /></button>;
  return (
    <section className="lesson" aria-label={t("Build a robot")}>
      <div className="line"><small className="grow muted">{t("Build a robot")} · {Math.min(state.step + 1, state.of)}/{state.of}</small>{close}</div>
      <div className="steps"><i style={{ width: `${(state.step / state.of) * 100}%` }} /></div>
      {text ? (
        <div key={`${state.code} ${state.ready}`} className="step">
          <h4>{t(text.name)}{!!state.ready && ` (${state.ready + 1})`}</h4>
          <p className="small">{t(text.text)}</p>
          {text.more && <p className="small muted">{t(text.more)}</p>}
          {state.instance && state.distance != null && <p className="small"><b className="num">{number(state.distance, 0)} mm</b> {t("from its place")}</p>}
          <div className="line">
            {!state.instance && <button className="main" onClick={() => put(false)}>{t("Take the item")}</button>}
            <span className="grow" />
            <button className="soft" onClick={() => put(true)}>{t("Put it there")}</button>
          </div>
        </div>
      ) : (
        <div className="step">
          <h4>{t("Your robot can drive")}</h4>
          <p className="small">{t("The frame is closed, the weight is low and the perimeter is in the rules. Known mass: {0} kg.", number(state.mass ?? 0, 1))}</p>
          <p className="small muted">{t("Next: add an elevator or an arm from “Template”, and connect the wires in “Wiring”.")}</p>
          <button className="main" onClick={test}>{t("Drive it")}</button>
        </div>
      )}
    </section>
  );
}
