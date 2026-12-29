/** Parts and robots from and to Onshape */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { error, t } from "./i18n";
import { Check, Dialog, Icon, Row } from "./parts";
import { attempt, s, say, set, take, viewport } from "./store";

type Tab = { id: string; name: string; kind: "parts" | "assembly" };
type Found = { name: string; place: string; tabs: Tab[]; chosen: string };
type Phase = "" | "asks" | "translates" | "loads" | "reads" | "writes" | "sends";
type State = {
  host: string | null; secure_store: boolean; calls: number;
  job: { kind: "import" | "export" | ""; phase: Phase; seconds: number; error: string | null; result: { items?: number; link?: string } | null };
};

const STEPS: Record<"import" | "export", [Phase, string][]> = {
  import: [["asks", "Ask Onshape"], ["translates", "Onshape makes the file"], ["loads", "Load the file"], ["reads", "Read the parts"]],
  export: [["writes", "Write the robot"], ["sends", "Send it"], ["translates", "Onshape reads the file"]],
};

/** The steps of the work, so a wait of minutes is not a mystery */
function Progress({ job }: { job: State["job"] }) {
  const steps = STEPS[job.kind || "import"];
  const now = steps.findIndex(([id]) => id === job.phase);
  return (
    <ol className="stages">
      {steps.map(([id, name], i) => (
        <li key={id} className={i < now ? "done" : i === now ? "now" : ""}><span>{i < now ? <Icon name="check" size={13} /> : i === now ? <i className="busy" /> : null}</span>{t(name)}{i === now && <small className="num muted">{t("{0} s", job.seconds)}</small>}</li>
      ))}
    </ol>
  );
}

function KeyForm({ state, done }: { state: State; done: (s: State) => void }) {
  const [host, setHost] = useState(state.host ?? "cad.onshape.com");
  const [access, setAccess] = useState("");
  const [secret, setSecret] = useState("");
  return (
    <form className="grid1" onSubmit={(e) => (e.preventDefault(), void attempt(async () => done(await call("onshape_key", { host, access, secret }))))}>
      <p>{t("Onshape needs a key of your own account. You enter it one time.")}</p>
      <ol className="small">
        <li><a href={`https://${/^[a-z0-9-]+\.onshape\.com$/.test(host) ? host : "cad.onshape.com"}/user/developer/apiKeys`} target="_blank" rel="noreferrer">{t("Open the page for API keys")}</a></li>
        <li>{t("Make a key that can read and write documents.")}</li>
        <li>{t("Copy both parts of it into the fields.")}</li>
      </ol>
      <Row name={t("Access key")}><input aria-label={t("Access key")} value={access} spellCheck={false} autoComplete="off" onChange={(e) => setAccess(e.target.value)} /></Row>
      <Row name={t("Secret key")}><input type="password" aria-label={t("Secret key")} value={secret} autoComplete="off" onChange={(e) => setSecret(e.target.value)} /></Row>
      <Row name={t("Address")}><input aria-label={t("Address")} value={host} spellCheck={false} onChange={(e) => setHost(e.target.value)} /></Row>
      <p className="small muted">{t("The key stays in the key store of this computer. It is never in a project or a log. Onshape allows a limited number of API calls each year; one transfer needs about ten.")}</p>
      <div className="line"><span className="grow" />{state.host && <button type="button" className="soft" onClick={() => done(state)}>{t("Cancel")}</button>}<button className="main" disabled={!access.trim() || !secret.trim() || !state.secure_store}>{t("Save key")}</button></div>
    </form>
  );
}

function Import({ start }: { start: (name: string, args: object) => void }) {
  const [link, setLink] = useState("");
  const [found, setFound] = useState<Found | null>(null);
  const [tab, setTab] = useState("");
  const look = (address: string) => attempt(async () => {
    const r = await call<Found>("onshape_open", { link: address });
    setFound(r);
    setTab(r.chosen);
  });
  const chosen = found?.tabs.find((x) => x.id === tab);
  return (
    <>
      <form className="line" onSubmit={(e) => (e.preventDefault(), void look(link))}>
        <input className="grow" autoFocus aria-label={t("Link of the document")} placeholder="https://cad.onshape.com/documents/…" value={link} spellCheck={false}
          onChange={(e) => (setLink(e.target.value), setFound(null))} />
        <button className={found ? "soft" : "main"} disabled={!link.trim()}>{t("Look")}</button>
      </form>
      {found ? (
        <>
          <h4>{found.name}</h4>
          <div className="list pick" role="listbox" aria-label={t("Tabs")}>
            {found.tabs.map((x) => <button key={x.id} role="option" aria-selected={x.id === tab} onClick={() => setTab(x.id)}><span className="line tight"><Icon name={x.kind === "assembly" ? "group" : "cube"} /><span className="grow cut">{x.name}</span><small className="muted">{x.kind === "assembly" ? t("Assembly") : t("Parts")}</small></span></button>)}
          </div>
          <p className="small muted">{chosen?.kind === "assembly" ? t("Names, colours, places and groups come too. The mass is not in the file, so choose the materials after it.") : t("Names, colours, part numbers and the mass from the material come too.")}</p>
          <div className="line"><span className="grow" /><button className="main" disabled={!chosen} onClick={() => start("onshape_import", { place: found.place, tab, kind: chosen!.kind, name: chosen!.name })}>{t("Add to the robot")}</button></div>
        </>
      ) : <p className="small muted">{t("Open the document in Onshape and copy its address from the browser. Take only documents that you may use.")}</p>}
    </>
  );
}

function Export({ start }: { start: (name: string, args: object) => void }) {
  const [name, setName] = useState(s.state!.document.name);
  const [open, setOpen] = useState(false);
  const [makers, setMakers] = useState(false);
  return (
    <form className="grid1" onSubmit={(e) => (e.preventDefault(), start("onshape_export", { name, public: open, makers }))}>
      <Row name={t("Name")}><input aria-label={t("Name")} value={name} onChange={(e) => setName(e.target.value)} /></Row>
      <Check value={open} onChange={setOpen}>{t("Public document")}</Check>
      <p className={open ? "small warn" : "small muted"}>{open ? t("Everyone can see and copy it.") : t("The free plan of Onshape has only public documents. Then Onshape refuses a private one.")}</p>
      <Check value={makers} onChange={setMakers}>{t("Send the real shapes of makers too")}</Check>
      {makers && <p className="small warn">{t("Files of makers often must not be shared. Without this, simple shapes take their place.")}</p>}
      <p className="small muted">{t("Onshape gets a new document with the exact solids, names and groups. The steps of the parts stay here.")}</p>
      <div className="line"><span className="grow" /><button className="main" disabled={!name.trim()}>{t("Send to Onshape")}</button></div>
    </form>
  );
}

export function OnshapeDialog() {
  const [state, setState] = useState<State | null>(null);
  const [side, setSide] = useState<"import" | "export">("import");
  const [key, setKey] = useState(false);
  const running = !!state?.job.phase;
  const waited = useRef(false);
  useEffect(() => void attempt(async () => setState(await call<State>("onshape"))), []);
  useEffect(() => {
    if (!running) return;
    waited.current = true;
    const timer = setInterval(() => void call<State>("onshape").then(setState, () => {}), 400);
    return () => clearInterval(timer);
  }, [running]);
  // The end of a job that this window saw
  useEffect(() => {
    if (running || !waited.current || !state) return;
    waited.current = false;
    const items = state.job.result?.items;
    if (items) void attempt(async () => (await take(await call("state")), viewport.view?.fit(), say(t("The parts from Onshape are in the robot.")), set({ dialog: null })));
  }, [running]);
  const start = (name: string, args: object) => void attempt(async () => setState(await call<State>(name, args)));
  const close = () => set({ dialog: null });
  const body = () => {
    if (!state) return <i className="busy" />;
    if (running) return <><Progress job={state.job} /><p className="small muted">{t("A large robot needs some minutes. You can close this window and work on.")}</p><div className="line"><span className="grow" /><button className="soft" onClick={() => start("onshape_stop", {})}>{t("Stop")}</button></div></>;
    if (!state.host || key) return <KeyForm state={state} done={(x) => (setState(x), setKey(false))} />;
    const { result } = state.job;
    return (
      <>
        <div className="segments" role="group">
          <button aria-pressed={side === "import"} onClick={() => setSide("import")}>{t("From Onshape")}</button>
          <button aria-pressed={side === "export"} onClick={() => setSide("export")}>{t("To Onshape")}</button>
        </div>
        {state.job.error && state.job.kind === side && <p className="small err">{error(state.job.error)}</p>}
        {side === "export" && result?.link && <p className="ok">{t("The robot is in Onshape.")} <a href={result.link} target="_blank" rel="noreferrer">{t("Open it")}</a></p>}
        {side === "import" ? <Import start={start} /> : <Export start={start} />}
        <p className="small muted line tight"><span className="grow">{state.host}</span><button className="link" onClick={() => setKey(true)}>{t("Change key")}</button><button className="link" onClick={() => start("onshape_key", {})}>{t("Forget key")}</button></p>
      </>
    );
  };
  return <Dialog title="Onshape" onClose={close}>{body()}</Dialog>;
}
