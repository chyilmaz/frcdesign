/** The first robot in small steps. The window sees when a step is done; nothing is locked. */
import { useEffect, useState } from "react";
import { t } from "./i18n";
import { Icon } from "./parts";
import { s, set, useStore, type Tab } from "./store";

type Step = { name: string; text: string; done: () => boolean; show?: () => void };

const tab = (tab: Tab) => () => set({ tab });
const joints = () => s.state!.document.assemblies.flatMap((a) => a.joints);

const steps = (): Step[] => [
  { name: t("Add a chassis"), text: t("Open “Template”, keep “Swerve drive” and add it to the robot. Every size can be changed later."), done: () => s.state!.document.mechanisms.some((m) => m.type === "drivetrain"), show: () => set({ dialog: "template" }) },
  { name: t("Add an arm or an elevator"), text: t("Open “Template” again and choose an arm or an elevator."), done: () => joints().some((j) => j.kind !== "fixed"), show: () => set({ dialog: "template" }) },
  { name: t("Move the joint"), text: t("Choose the joint at the lower left and pull its slider on the right side."), done: () => Object.values(s.values).some((v) => v !== 0) },
  { name: t("Read the checks"), text: t("The rules of the season are below the robot. Look at the lines that need attention, then find items in the same place."), done: () => !!s.overlaps && s.overlaps !== "busy", show: tab("checks") },
  { name: t("Drive"), text: t("Choose the drivetrain in “Simulation” and press “Drive”. The keys are shown in the view."), done: () => s.driving, show: tab("simulate") },
  { name: t("Make an own part"), text: t("Press “Part”, draw or change the sketch, and leave it. Then click a face and add a hole on it."), done: () => s.state!.document.parts.some((p) => p.features.some((f) => f.type === "hole" && f.enabled !== false)) },
  { name: t("Save"), text: t("Save the project. An unsaved change shows a dot behind the name."), done: () => !!s.state!.path && !s.state!.dirty },
];

export function Lesson() {
  const [at, setAt] = useState(0);
  const list = steps();
  const step = list[at];
  // A step that is done stays done, also when the person takes the change back
  const done = useStore(() => !!step?.done());
  useEffect(() => {
    if (!done) return;
    const wait = setTimeout(() => setAt(at + 1), 900);
    return () => clearTimeout(wait);
  }, [done, at]);
  const close = () => set({ lesson: false });
  return (
    <section className="lesson" aria-label={t("First robot")}>
      <div className="line"><small className="grow muted">{t("First robot")} · {Math.min(at + 1, list.length)}/{list.length}</small><button className="icon" aria-label={t("Close")} onClick={close}><Icon name="x" size={13} /></button></div>
      {step ? (
        <>
          <h4>{step.name}{done && " ✓"}</h4>
          <p className="small">{step.text}</p>
          <div className="line">
            {step.show && <button className="soft" onClick={step.show}>{t("Show me")}</button>}
            <span className="grow" />
            <button className="soft" onClick={() => setAt(at + 1)}>{t("Skip")}</button>
          </div>
        </>
      ) : (
        <>
          <h4>{t("The first robot is ready")}</h4>
          <p className="small">{t("Next: put parts together with the key J, and print a drill sheet from “Export”.")}</p>
          <button className="main" onClick={close}>{t("Close")}</button>
        </>
      )}
    </section>
  );
}
