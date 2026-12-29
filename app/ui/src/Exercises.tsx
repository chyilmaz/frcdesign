/** Robots with one fault each. The program decides when it is repaired. */
import { useEffect, useState } from "react";
import { call } from "./api";
import { mayLeave } from "./Dialogs";
import { t } from "./i18n";
import { Dialog, Icon } from "./parts";
import { change, set, useStore } from "./store";

type State = { id: string; done: boolean; goals: { code: string; done: boolean }[] };

const EXERCISES: Record<string, { name: string; about: string; help: string }> = {
  overlap: { name: "Two plates in one place", about: "Two parts cannot be in the same place. Find them and move one.", help: "Press “Find items in the same place” in “Checks”. Then select the side plate and change Z on the right side; the base plate is 6 mm thick." },
  holes: { name: "Holes for screws", about: "The plate needs four holes for M5 or number 10 screws, not too near to the edge.", help: "Click the upper face, press “Hole” and give 5.1 mm. One hole step can have four points. Keep each hole 8 mm or more from the edge." },
  perimeter: { name: "A frame that is too large", about: "The frame perimeter is over the limit of the season. Make the chassis smaller.", help: "Look at the rule in “Checks”. The easy way: delete the chassis and add a new one from “Template” with smaller sizes." },
  weight: { name: "A robot that is too heavy", about: "One part has nearly all of the weight. Find it and make it lighter; do not delete it.", help: "The list of parts shows the mass of each one. Give the cover plate another material or a smaller thickness." },
  reach: { name: "An arm that goes too high", about: "The robot is low enough as drawn, but the arm can go over the height limit.", help: "Select the shoulder joint at the lower left. Its limits decide how far the arm turns. The check uses every position between them." },
  ratio: { name: "A slow drivetrain", about: "The gears are wrong for driving. Choose a ratio with a free speed from 4 to 5 m/s.", help: "Open “Simulation” and select the drivetrain. A smaller ratio is faster. The speed is motor speed ÷ ratio × wheel circumference." },
  can: { name: "Two devices with one number", about: "Two motor controllers have the same CAN ID, so the robot program cannot tell them apart.", help: "Click the failed line in “Checks”: it selects the device. Then change its CAN ID on the right side to a free number." },
  wire: { name: "A wire that is too thin", about: "A 40 A breaker protects a wire that is too thin for it. Keep the breaker and choose the right wire.", help: "Open “Wiring”. A smaller AWG number is a thicker wire. The rule in “Checks” shows the thinnest wire that is allowed." },
};
const GOALS: Record<string, string> = {
  both_plates: "Both plates are in the robot", no_overlap: "No items are in the same place", four_holes: "Four holes of 5 to 5.5 mm, 8 mm from the edge", four_modules: "Four swerve modules",
  perimeter: "The frame perimeter is allowed", cover: "The cover plate is in the robot", weight: "The weight is allowed", arm_moves: "The arm turns 20° or more", reach_height: "The arm stays under the height limit",
  speed: "Free speed from 4 to 5 m/s", four_devices: "Four motor controllers", can_ok: "Every CAN device has its own ID", breaker_40: "The breaker has 40 A", wires_ok: "The wire fits its breaker",
};

const start = async (id: string) => {
  if (!(await mayLeave())) return;
  if (await change("exercise_start", { id })) set({ dialog: null, lesson: false, tab: id === "ratio" ? "simulate" : id === "wire" ? "wiring" : id === "weight" ? "bom" : "checks" });
};

export function ExercisesDialog() {
  const [list, setList] = useState<{ id: string; done: boolean }[]>([]);
  useEffect(() => void call("exercises").then(setList), []);
  return (
    <Dialog wide title={t("Exercises")} onClose={() => set({ dialog: null })}>
      <p className="muted">{t("Each exercise is a small robot with one fault. Repair it with the same tools and checks that you use for your robot.")}</p>
      <div className="exercises">
        {list.map(({ id, done }, i) => (
          <button key={id} onClick={() => start(id)}>
            <i className={done ? "done" : ""}>{done ? "✓" : i + 1}</i>
            <span><b>{t(EXERCISES[id]!.name)}</b><small>{t(EXERCISES[id]!.about)}</small></span>
          </button>
        ))}
      </div>
    </Dialog>
  );
}

/** The goals next to the robot while an exercise is open */
export function Exercise() {
  const revision = useStore((x) => `${x.state!.project} ${x.state!.revision}`);
  const [state, setState] = useState<State | null>(null);
  const [help, setHelp] = useState(false);
  const [closed, setClosed] = useState("");
  useEffect(() => {
    let live = true;
    // After the change is drawn; the goals need the shapes
    const wait = setTimeout(() => call<State | null>("exercise_state").then((now) => live && setState(now), () => {}), 200);
    return () => ((live = false), clearTimeout(wait));
  }, [revision]);
  useEffect(() => setHelp(false), [state?.id]);
  const text = state && EXERCISES[state.id];
  if (!state || !text || closed === state.id) return null;
  return (
    <section className="lesson" aria-label={t("Exercise")}>
      <div className="line"><small className="grow muted">{t("Exercise")}</small><button className="icon" aria-label={t("Close")} onClick={() => setClosed(state.id)}><Icon name="x" size={13} /></button></div>
      <h4>{t(text.name)}</h4>
      <p className="small">{t(text.about)}</p>
      <ul className="goals">{state.goals.map((g) => <li key={g.code} className={g.done ? "ok" : ""}><i>{g.done ? "✓" : "○"}</i>{t(GOALS[g.code] ?? g.code)}</li>)}</ul>
      {help && !state.done && <p className="small">{t(text.help)}</p>}
      <div className="line">
        {state.done ? <b className="ok grow">{t("Repaired!")}</b> : <button className="soft" aria-pressed={help} onClick={() => setHelp(!help)}>{t("Help")}</button>}
        {!state.done && <span className="grow" />}
        <button className={state.done ? "main" : "soft"} onClick={() => set({ dialog: "exercises" })}>{t(state.done ? "Next exercise" : "All exercises")}</button>
      </div>
    </section>
  );
}
