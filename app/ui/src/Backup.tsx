/** Copies of a project in another place: a folder, and Google Drive */
import { useEffect, useState } from "react";
import { call, chooseFile, inApp } from "./api";
import { mayLeave } from "./Dialogs";
import { error, number, t } from "./i18n";
import { Dialog, Icon, Num, Row } from "./parts";
import { settingsPage } from "./Pages";
import { attempt, say, set, take } from "./store";
import { when } from "./Versions";

type Config = { folder: string | null; every_min: number; keep: number; warn_hours: number; drive_client: string; drive: boolean };
type Target = { last: number | null; error: string | null; warn: "failed" | "old" | null };
type State = { config: Config; folder: Target; drive: Target & { connected: boolean; connecting: boolean; secret: boolean }; warn: "failed" | "old" | null };

function useBackup(every: number) {
  const [state, setState] = useState<State | null>(null);
  useEffect(() => {
    const read = () => void call<State>("backup").then((n) => setState((o) => (JSON.stringify(o) === JSON.stringify(n) ? o : n)), () => {});
    read();
    const timer = setInterval(read, every);
    return () => clearInterval(timer);
  }, []);
  return [state, setState] as const;
}

/** Only visible when the person must do something */
export function BackupChip() {
  const [state] = useBackup(5000);
  if (!state?.warn) return null;
  return <button className="soft chip err" onClick={() => settingsPage("backup")}>{state.warn === "failed" ? t("Backup failed") : t("The last backup is old")}</button>;
}

function Last({ x }: { x: Target }) {
  return (
    <>
      <p className="small muted">{x.last ? t("Last copy of this project: {0}", when(x.last)) : t("There is no copy of this project yet.")}</p>
      {x.error && <p className="small err">{error(x.error)}</p>}
      {x.warn === "old" && <p className="small warn">{t("Newer changes have no copy.")}</p>}
    </>
  );
}

/** Settings → Backup */
export function BackupSettings() {
  const [state, setState] = useBackup(1500);
  const [places, setPlaces] = useState<string[]>([]);
  const [client, setClient] = useState<string | null>(null);
  const [secret, setSecret] = useState("");
  useEffect(() => void call<string[]>("backup_places").then(setPlaces, () => {}), []);
  if (!state) return <i className="busy" />;
  const { config, folder, drive } = state;
  const put = (x: Partial<Config>) => attempt(async () => setState(await call("backup_set", { config: { ...config, ...x } })));
  const choose = async () => {
    const path = await chooseFile("folder", t("Folder for backups"), []);
    if (path) await put({ folder: path });
  };
  const connect = () => attempt(async () => {
    // The place for the page must be open at once; a browser blocks one that comes later
    const page = inApp ? null : window.open("", "_blank");
    await call("backup_set", { config: { ...config, drive_client: (client ?? config.drive_client).trim() } });
    const { url } = await call<{ url: string }>("drive_connect", { secret });
    setSecret("");
    if (page) page.location.href = url;
    else await openLink(url);
  });
  const on = config.folder || config.drive;
  return (
    <>
      <p className="small muted">{t("After each save, and during long work, a complete copy of the project goes to another place. It has no CAD files of makers.")}</p>
      <h4>{t("Folder")}</h4>
      {config.folder ? (
        <>
          <div className="line tight"><span className="grow cut" title={config.folder}><Icon name="group" /> {config.folder}</span><button className="soft" onClick={choose}>{t("Other folder")}</button><button className="soft" onClick={() => put({ folder: null })}>{t("Turn off")}</button></div>
          <Last x={folder} />
        </>
      ) : (
        <div className="line">
          {places.map((p) => <button key={p} className="main" title={p} onClick={() => put({ folder: p })}>{t("Use the folder of Google Drive")}{places.length > 1 && `: ${p.match(/GoogleDrive-([^/]+)/)?.[1] ?? p}`}</button>)}
          <button className="soft" onClick={choose}>{t("Choose a folder")}</button>
        </div>
      )}
      <details open={config.drive || drive.connecting || undefined}>
        <summary>{t("Google Drive without its program")}</summary>
        {drive.connected && config.drive ? (
          <>
            <div className="line tight"><span className="grow">{t("Google Drive is connected.")}</span><button className="soft" onClick={() => attempt(async () => setState(await call("drive_disconnect")))}>{t("Disconnect")}</button></div>
            <Last x={drive} />
          </>
        ) : (
          <form className="grid1" onSubmit={(e) => (e.preventDefault(), void connect())}>
            <p className="small muted">{t("This needs an own client ID from the Google Cloud, of the type for desktop applications. The file docs/backup.md tells how. FRCDesign sees only the files that it made.")}</p>
            <Row name={t("Client ID")}><input aria-label={t("Client ID")} value={client ?? config.drive_client} spellCheck={false} onChange={(e) => setClient(e.target.value)} /></Row>
            <Row name={t("Client secret")}><input type="password" aria-label={t("Client secret")} placeholder={drive.secret ? "••••••••" : t("only if Google gave one")} value={secret} onChange={(e) => setSecret(e.target.value)} /></Row>
            {drive.error && <p className="small err">{error(drive.error)}</p>}
            <div className="line"><span className="grow small muted">{drive.connecting && t("Waiting for the browser…")}</span><button className="soft" disabled={!(client ?? config.drive_client).trim()}>{t("Connect")}</button></div>
          </form>
        )}
      </details>
      {on && (
        <>
          <Row name={t("Newest copies that always stay")}><Num value={config.keep} whole min={1} max={1000} onChange={(v) => put({ keep: v! })} /></Row>
          <p className="small muted">{t("Also the last copy of each day stays for 30 days.")}</p>
          <Row name={t("Copy work that is not saved after")}><Num value={config.every_min} unit="min" whole min={1} max={1440} onChange={(v) => put({ every_min: v! })} /></Row>
          <Row name={t("Warn when changes have no copy for")}><Num value={config.warn_hours} unit="h" whole min={1} max={8760} onChange={(v) => put({ warn_hours: v! })} /></Row>
          <div className="line"><span className="grow" /><button className="soft" onClick={() => set({ dialog: "backups" })}>{t("Restore a copy")}</button><button className="main" onClick={() => attempt(async () => (setState(await call("backup_now")), say(t("The copy is complete."))))}>{t("Back up now")}</button></div>
        </>
      )}
    </>
  );
}

const openLink = async (url: string) => (await import("@tauri-apps/api/core")).invoke("open_link", { url });

type Copy = { at: number; bytes: number | null; drive?: string };
type Found = { folder: { dir: string; name: string; copies: Copy[] }[]; drive: (Copy & { name: string; drive: string })[] };

export function Backups() {
  const [all, setAll] = useState<Found | null>(null);
  useEffect(() => void attempt(async () => setAll(await call("backup_list"))), []);
  const restore = async (args: object) => {
    if (!(await mayLeave())) return;
    const ok = await attempt(async () => (await take(await call("backup_restore", args)), true));
    if (ok) (set({ dialog: null }), say(t("The copy is open as a new project. Save it where you want.")));
  };
  const line = (c: Copy, args: object) => (
    <div key={`${c.at}${c.drive ?? ""}`} className="line tight"><span className="grow">{when(c.at)} <small className="muted">{c.bytes !== null && `${number(Math.ceil(c.bytes / 1024), 0)} KB`}</small></span><button className="soft" onClick={() => restore(args)}>{t("Open")}</button></div>
  );
  return (
    <Dialog wide title={t("Copies of projects")} onClose={() => set({ dialog: null })}>
      {!all && <i className="busy" />}
      {all && !all.folder.length && !all.drive.length && <p className="muted">{t("There is no copy yet.")}</p>}
      {all?.folder.map((p) => <details key={p.dir} open={all.folder.length === 1}><summary><b>{p.name}</b> · {t("Copies: {0}", p.copies.length)}</summary>{p.copies.map((c) => line(c, { dir: p.dir, at: c.at }))}</details>)}
      {!!all?.drive.length && <><h4>Google Drive</h4>{all.drive.map((c) => <div key={c.drive}>{line({ ...c, bytes: c.bytes }, { drive: c.drive })}<small className="muted">{c.name}</small></div>)}</>}
    </Dialog>
  );
}
