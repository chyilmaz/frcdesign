/** Files of makers: a folder of the team, or one file for one component */
import { useEffect, useState } from "react";
import { call, chooseFile } from "./api";
import { error, t } from "./i18n";
import { Dialog } from "./parts";
import { forget } from "./thumbs";
import { attempt, loadLibrary, redraw, set, useStore } from "./store";
import type { Component } from "./types";

type State = { running: boolean; total: number; done: number; now: string[]; failed: [string, string][]; files: number };

const refresh = async () => (forget(), await loadLibrary(), await redraw());

export function PartsFolder() {
  const [state, setState] = useState<State | null>(null);
  const running = state?.running ?? false;
  useEffect(() => {
    let live = true;
    void call<State>("parts_state").then((x) => live && setState(x));
    if (!running) return () => void (live = false);
    let shown = 0;
    const timer = setInterval(async () => {
      const x = await call<State>("parts_state");
      if (!live) return;
      setState(x);
      // The library gets the new files in groups
      if (!x.running || x.files >= shown + 20) (shown = x.files, void attempt(refresh));
    }, 700);
    return () => (clearInterval(timer), void (live = false));
  }, [running]);
  const start = () => attempt(async () => {
    const path = await chooseFile("folder", t("Folder with STEP files"), []);
    if (path) setState(await call<State>("connect_parts", { path }));
  });
  const fetch = () => attempt(async () => setState(await call<State>("fetch_parts")));
  const wanted = useStore((x) => [...x.library.values()].filter((c) => c.cadFile && !c.cad && c.shape?.kind !== "tube" && c.shape?.kind !== "hex_shaft").length);
  return (
    <Dialog title={t("Real shapes of parts")} onClose={() => set({ dialog: null })} actions={
      running ? <button className="soft" onClick={() => attempt(() => call("stop_parts"))}>{t("Stop")}</button> : <><button className="soft" onClick={start}>{t("Choose folder")}</button>{wanted > 0 && <button className="main" onClick={fetch}>{t("Download {0} parts", wanted)}</button>}</>
    }>
      <p>{t("The program downloads the files that the makers offer (REV, CTR Electronics, WCP, goBILDA). A folder with STEP files of your team works too.")}</p>
      <p className="small muted">{t("The files stay on this computer and are never part of a project file. This can take some minutes; you can close this window and work on.")}</p>
      {state && (running || state.total > 0) && (
        <>
          <progress value={state.done} max={state.total || 1} />
          <p className="small">{t("{0} of {1} files", state.done, state.total)}{state.now.length > 0 && <span className="muted"> · {state.now.join(", ")}</span>}</p>
        </>
      )}
      {state && !running && <p className="small">{t("{0} components have a file of the maker.", state.files)}</p>}
      {state && state.failed.length > 0 && (
        <details><summary className="warn">{t("{0} files could not be read", state.failed.length)}</summary>
          <ul className="small">{state.failed.map(([name, why]) => <li key={name}>{name}: {error(why)}</li>)}</ul>
        </details>
      )}
    </Dialog>
  );
}

/** Buttons in the card of a component */
export function MakerFile({ c }: { c: Component }) {
  const busy = useStore((x) => x.busy > 0);
  if (c.shape?.kind === "tube" || c.shape?.kind === "hex_shaft") return null;
  const put = (path: string | null, up?: string) => attempt(async () => (await call("component_file", { component: c.id, path, up }), await refresh()));
  const choose = async () => {
    const path = await chooseFile("open", t("STEP file of this component"), [{ name: "STEP", extensions: ["step", "stp"] }]);
    if (path) await put(path);
  };
  return (
    <p className="small">
      {c.cad ? <span className="muted">{t("Shape: file of the maker")} · {c.cad.fileName} </span> : <span className="muted">{t("Shape: simple form with the correct size")} </span>}
      <button className="link" disabled={busy} onClick={choose}>{c.cad ? t("Change file") : t("Use a STEP file")}</button>
      {c.cad && <> · <button className="link" disabled={busy} onClick={() => put(null)}>{t("Remove file")}</button></>}
    </p>
  );
}
