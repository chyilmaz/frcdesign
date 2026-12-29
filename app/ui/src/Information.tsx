/** What this computer and this program are, and a text about it that the person can give to others */
import { useEffect, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { attempt, s, saveSettings, say, useStore, viewport } from "./store";

type Computer = {
  version: string; format: number; system: string; processor: string; cores: number; memory: number | null; processes: number; most_processes: number; shapes_bytes: number;
  parts: number; items: number; wires: number; maker_files: number; errors: number; warnings: number; seconds: number; settings: string[];
};

const SYSTEMS: Record<string, string> = { macos: "macOS", windows: "Windows", linux: "Linux" };
/** These draw with the processor and not with a graphics card */
const SLOW = /swiftshader|llvmpipe|softpipe|basic render|software/i;

export function Information() {
  const [x, setX] = useState<Computer | null>(null);
  const low = useStore((x) => x.settings!.low_power);
  useEffect(() => void attempt(async () => setX(await call("computer"))), [low]);
  if (!x) return <p className="muted">{t("Calculating…")}</p>;
  const { renderer, triangles } = viewport.view?.about() ?? { renderer: "?", triangles: 0 };
  const canvas = viewport.view?.renderer.domElement;
  const lines: [string, string, string][] = [
    ["Version", t("Version"), x.version],
    ["System", t("System"), `${SYSTEMS[x.system] ?? x.system}, ${x.processor}, ${x.cores} ${t("cores")}`],
    ["Memory", t("Memory"), x.memory ? `${number(x.memory / 2 ** 30, 0)} GB` : t("unknown")],
    ["Graphics", t("Graphics"), renderer],
    ["Picture", t("Picture"), `${canvas?.width} × ${canvas?.height}, ${number(triangles, 0)} ${t("triangles")}`],
    ["Geometry processes", t("Geometry processes"), t("{0} of at most {1}", x.processes, x.most_processes)],
    ["Shapes in the memory", t("Shapes in the memory"), `${number(x.shapes_bytes / 2 ** 20, 0)} MB`],
    ["Open project", t("Open project now"), t("{0} items, {1} own parts, {2} wires", x.items, x.parts, x.wires)],
    ["Files of makers", t("Files of makers"), String(x.maker_files)],
    ["Problems since the start", t("Problems since the start"), t("{0} errors, {1} warnings", x.errors, x.warnings)],
  ];
  const report = ["FRCDesign", ...lines.map(([, name, v]) => `${name}: ${v}`), `${t("Project format")}: ${x.format}`, `${t("Window")}: ${innerWidth} × ${innerHeight}, ${devicePixelRatio}×`, `${t("Changed settings")}: ${x.settings.join(", ") || "–"}`].join("\n");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(report);
      say(t("The report is copied."));
    } catch {
      const area = document.querySelector<HTMLTextAreaElement>(".report");
      area?.select();
      say(document.execCommand("copy") ? t("The report is copied.") : t("Copy the selected text."));
    }
  };
  return (
    <>
      {SLOW.test(renderer) && !low && (
        <div className="line"><span className="warn grow">{t("This computer draws without a graphics card. Low power mode makes the window faster.")}</span><button className="soft" onClick={() => saveSettings({ ...s.settings!, low_power: true })}>{t("Low power mode")}</button></div>
      )}
      <dl>{lines.map(([key, name, v]) => <div key={key}><dt>{name}</dt><dd>{v}</dd></div>)}</dl>
      <h4>{t("Report")}</h4>
      <textarea className="report" readOnly rows={7} value={report} aria-label={t("Report")} />
      <div className="line"><button className="main" onClick={copy}>{t("Copy a report")}</button><span className="small muted grow">{t("This text is all of it. It has no names, no paths and no parts of the project.")}</span></div>
    </>
  );
}
