/** Work with a team over its own server: account, sharing, sending and getting changes, history */
import { type FormEvent, type ReactNode, useEffect, useState } from "react";
import { call, chooseFile, confirm } from "./api";
import { type Change, type Comparison } from "./changes";
import { save } from "./commands";
import { mayLeave } from "./Dialogs";
import { t } from "./i18n";
import { Dialog, Icon, Pick, Row } from "./parts";
import { attempt, s, say, set, take, useStore } from "./store";
import { Changes, show3d, startMerge, when } from "./Versions";

type Version = { n: number; at: number; author: string; note: string };
type Role = "read" | "edit" | "manage";
type Account = { server: string; user: string; login: string; name: string; admin: boolean };
export type TeamState = {
  account: Account | null; signed_in: boolean; secure_store: boolean; link: { server: string; project: string; base: number } | null; offline: boolean;
  state: "none" | "other_server" | "sign_in" | "gone" | "set_back" | "both" | "newer" | "to_send" | "up_to_date"; waiting?: boolean;
  project?: { name: string; role: Role; everyone: Role | null; members: { id: string; name: string; role: Role }[] }; newest?: Version | null; versions?: Version[];
  missing?: { sha256?: string; component?: string; name: string; part?: string }[];
};
type Shared = { id: string; name: string; role: Role; newest: Version };

const STATE = {
  none: "Not shared", other_server: "This project is on another server", sign_in: "Sign in again", gone: "This project is not on the server any more, or you are not a member", set_back: "The server has an older state than this project",
  both: "Changes on both sides", newer: "There is a newer version", to_send: "Changes to send", up_to_date: "Up to date",
} as const;
const ROLE = {
  read: "can look", edit: "can change", manage: "can manage",
} as const;

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
const put = (team: TeamState) => void (same(team, s.team) || set({ team }));

/** Follows the state of the core, which looks at the server by itself */
export function followTeam() {
  const read = () => void call<TeamState>("team").then(put, () => {});
  read();
  setInterval(read, 2500);
}

/** A request that gives the state of the team, and of the project if it changed */
async function act<T = any>(name: string, args: object = {}): Promise<T | undefined> {
  return attempt(async () => {
    const r = await call(name, args);
    if (r?.state?.document) await take(r.state);
    if (r?.team) put(r.team);
    else if (r?.signed_in !== undefined) put(r);
    return r;
  });
}
const admin = (name: string, args: object = {}) => attempt(() => call("team_admin", { name, args }));

export function TeamChip() {
  const team = useStore((x) => x.team);
  // The state changes with each change of the project
  const revision = useStore((x) => x.state?.revision);
  useEffect(() => void call<TeamState>("team").then(put, () => {}), [revision]);
  if (!team || (!team.account && !team.link)) return null;
  const look = team.offline ? "off" : team.state === "up_to_date" ? "good" : team.state === "none" ? "off" : "wait";
  return (
    <button className="soft chip" title={t("Team")} onClick={() => set({ dialog: "team" })}>
      <i className={`state ${look}`} />{team.offline ? t("Offline") : team.state === "none" ? t("Team") : t(STATE[team.state])}
      {team.offline && (team.state === "to_send" || team.state === "both") && <span className="muted">· {t("Changes to send")}</span>}
    </button>
  );
}

// ---- account ---------------------------------------------------------------------------------------------------------

/** Settings → Team */
export function TeamSettings() {
  const team = useStore((x) => x.team);
  if (!team) return null;
  return team.account && team.signed_in ? <Me account={team.account} /> : <Enter account={team.account} secure={team.secure_store} />;
}

/** The address after signing out */
let address = "";

function Enter({ account, secure }: { account: Account | null; secure: boolean }) {
  const [server, setServer] = useState(account?.server ?? address);
  const [found, setFound] = useState<{ server: string; open: boolean; ready: boolean } | null>(null);
  const [code, setCode] = useState<boolean | null>(null);
  const [form, setForm] = useState({ code: "", login: account?.login ?? "", name: "", password: "", again: "" });
  const field = (k: keyof typeof form, name: string, more: object = {}) => (
    <Row name={name}><input {...more} aria-label={name} value={form[k]} spellCheck={false} autoCapitalize="off" onChange={(e) => setForm({ ...form, [k]: e.target.value })} /></Row>
  );
  const look = (e: FormEvent) => (e.preventDefault(), attempt(async () => {
    const r = await call("team_server", { server });
    setFound(r);
    setServer(r.server);
    setCode((c) => c ?? !r.ready);
  }));
  if (!secure) return <p className="small muted">{t("This system has no key store, so the application cannot keep a session. Working with a team is off.")}</p>;
  if (!found) {
    return (
      <form className="grid1" onSubmit={look}>
        <p className="small muted">{t("Share projects over a server that your team runs. Everything else works without it.")}</p>
        <div className="line tight"><input aria-label={t("Address of the server")} placeholder={t("Address of the server, for example frc.example.org")} value={server} spellCheck={false} onChange={(e) => setServer(e.target.value)} /><button className="soft" disabled={!server.trim()}>{t("Continue")}</button></div>
      </form>
    );
  }
  const enter = (e: FormEvent) => {
    e.preventDefault();
    if (code && form.password !== form.again) return say(t("The two passwords are not the same."), "error");
    void act(code ? "team_register" : "team_login", { server: found.server, ...form, again: undefined }).then((r) => r && say(t("Signed in as {0}", r.account.name)));
  };
  return (
    <form className="grid1" onSubmit={enter}>
      <div className="line tight">
        <button type="button" className="soft" aria-pressed={!code} onClick={() => setCode(false)}>{t("Sign in")}</button>
        <button type="button" className="soft" aria-pressed={!!code} onClick={() => setCode(true)}>{t("I have a code")}</button>
        <span className="grow cut muted">{found.server}</span><button type="button" className="link" onClick={() => setFound(null)}>{t("Other server")}</button>
      </div>
      {!found.ready && <p className="small">{t("This server is new. The first code is in the file setup-code.txt in its data directory. The first account is the administrator.")}</p>}
      {found.open && <p className="small warn">{t("This connection has no encryption. Everybody in this network could read the password.")}</p>}
      {code && field("code", t("Code"))}
      {field("login", t("Name for signing in"), { autoComplete: "username" })}
      {code && field("name", t("Name that others see"))}
      {field("password", t("Password"), { type: "password", autoComplete: code ? "new-password" : "current-password" })}
      {code && field("again", t("Password again"), { type: "password", autoComplete: "new-password" })}
      {code && <p className="small muted">{t("At least 10 characters. With a code for a new password, the two names stay as they are.")}</p>}
      <div className="line"><span className="grow" /><button className="main" disabled={!form.password || (code ? !form.code.trim() : !form.login.trim())}>{code ? t("Use the code") : t("Sign in")}</button></div>
    </form>
  );
}

function Me({ account }: { account: Account }) {
  const [open, setOpen] = useState<"password" | "accounts" | null>(null);
  address = account.server;
  const everywhere = async () => {
    if (await confirm(t("Sign out on all computers?"), t("Sign out"), t("Cancel"))) await act("team_logout", { everywhere: true });
  };
  const toggle = (x: typeof open) => setOpen(open === x ? null : x);
  return (
    <>
      <p><b>{account.name}</b> <span className="muted">{account.login} · {account.server}{account.admin && ` · ${t("Administrator")}`}</span></p>
      <div className="line">
        <button className="soft" onClick={() => set({ dialog: "team" })}>{t("Projects of the team")}</button>
        {account.admin && <button className="soft" aria-expanded={open === "accounts"} onClick={() => toggle("accounts")}>{t("Accounts")}</button>}
        <button className="soft" aria-expanded={open === "password"} onClick={() => toggle("password")}>{t("Change password")}</button>
        <button className="soft" onClick={() => act("team_logout")}>{t("Sign out")}</button>
        <button className="soft" onClick={everywhere}>{t("Sign out everywhere")}</button>
      </div>
      {open === "password" && <Password close={() => setOpen(null)} />}
      {open === "accounts" && <Accounts me={account.user} />}
    </>
  );
}

function Password({ close }: { close: () => void }) {
  const [old, setOld] = useState("");
  const [next, setNext] = useState("");
  const change = (e: FormEvent) => (e.preventDefault(), attempt(async () => {
    await call("team_password", { old, new: next });
    close();
    say(t("The password is changed. Other computers must sign in again."));
  }));
  return (
    <form className="line tight" onSubmit={change}>
      <input type="password" aria-label={t("Old password")} placeholder={t("Old password")} value={old} onChange={(e) => setOld(e.target.value)} />
      <input type="password" aria-label={t("New password")} placeholder={t("New password")} value={next} onChange={(e) => setNext(e.target.value)} />
      <button className="main" disabled={!old || next.length < 10}>{t("Change")}</button>
    </form>
  );
}

type User = { id: string; login: string; name: string; admin: boolean; off: boolean };
type Code = { id: string; note: string; reset: boolean; admin: boolean; until: number };

function Accounts({ me }: { me: string }) {
  const [all, setAll] = useState<{ users: User[]; codes: Code[] } | null>(null);
  const [note, setNote] = useState("");
  const [code, setCode] = useState<{ name: string; code: string } | null>(null);
  const read = async () => setAll((await admin("users")) ?? null);
  useEffect(() => void read(), []);
  const act = async (name: string, args: object) => (await admin(name, args), await read());
  const make = async (name: string, args: object, who: string) => {
    const r = await admin(name, args);
    if (r) setCode({ name: who, code: r.code });
    await read();
  };
  const invite = (e: FormEvent) => (e.preventDefault(), setNote(""), void make("invite", { note }, note));
  if (!all) return <i className="busy" />;
  return (
    <div className="provider grid1 accounts">
      <form className="line tight" onSubmit={invite}>
        <input aria-label={t("Who gets the invitation")} placeholder={t("Who gets the invitation")} value={note} onChange={(e) => setNote(e.target.value)} />
        <button className="main" disabled={!note.trim()}>{t("Invite")}</button>
      </form>
      {code && (
        <div className="code">
          <p className="small">{t("Give this code to {0}. It works once, and it is shown only now.", code.name)}</p>
          <div className="line tight"><code>{code.code}</code><button className="soft" onClick={() => attempt(async () => (await navigator.clipboard.writeText(code.code), say(t("Copied"))))}><Icon name="copy" />{t("Copy")}</button></div>
        </div>
      )}
      <table><tbody>
        {all.users.map((u) => (
          <tr key={u.id} className={u.off ? "faint" : ""}>
            <td>{u.name} <small className="muted">{u.login}</small></td>
            <td className="end">
              {u.id === me ? <span className="muted">{t("Administrator")}</span> : (
                <>
                  <Pick label={t("Rights of {0}", u.name)} value={u.off ? "off" : u.admin ? "admin" : "member"} options={[["member", t("Member")], ["admin", t("Administrator")], ["off", t("Cannot sign in")]]} onChange={(x) => act("user_set", { user: u.id, off: x === "off", admin: x === "admin" })} />
                  <button className="soft" disabled={u.off} title={t("Makes a code with which this person sets a new password")} onClick={() => make("invite_reset", { user: u.id }, u.name)}>{t("New password")}</button>
                </>
              )}
            </td>
          </tr>
        ))}
        {all.codes.map((c) => (
          <tr key={c.id}><td className="muted">{c.note} <small>{c.reset ? t("code for a new password, until {0}", when(c.until)) : t("invited, until {0}", when(c.until))}</small></td><td className="end"><button className="soft" onClick={() => act("uninvite", { id: c.id })}>{t("Take back")}</button></td></tr>
        ))}
      </tbody></table>
    </div>
  );
}

// ---- project ---------------------------------------------------------------------------------------------------------

type Page = "history" | "members" | "projects";
/** The way back from the view */
let last: { page: Page; n: number | null } = { page: "history", n: null };

export function TeamDialog() {
  const team = useStore((x) => x.team);
  const [page, setPage] = useState<Page>(last.page);
  useEffect(() => void act("team_check"), []);
  last.page = page;
  const close = () => ((last = { page: "history", n: null }), set({ dialog: null }));
  if (!team) return null;
  const inside = team.account && team.signed_in;
  const shown = team.link ? page : "projects";
  const tab = (p: Page, name: string) => <button aria-current={shown === p || undefined} onClick={() => setPage(p)}>{name}</button>;
  return (
    <Dialog big title={t("Team")} onClose={close}>
      {!inside && <TeamSettings />}
      {team.link && <Work team={team} />}
      {!team.link && inside && <Share />}
      {(inside || team.link) && (
        <>
          <div className="tabs">{team.link && tab("history", t("History"))}{team.link && inside && tab("members", t("Members"))}{inside && tab("projects", t("Projects of the team"))}</div>
          {shown === "history" && <History versions={team.versions ?? []} base={team.link!.base} />}
          {shown === "members" && inside && <Members team={team} />}
          {shown === "projects" && inside && <Projects here={team.link?.project} />}
        </>
      )}
    </Dialog>
  );
}

function Work({ team }: { team: TeamState }) {
  const [note, setNote] = useState("");
  const dirty = team.state === "to_send" || team.state === "both";
  const newer = team.state === "newer" || team.state === "both";
  const newest = team.newest;
  const send = async (e: FormEvent) => {
    e.preventDefault();
    const r = await act("team_send", { note });
    if (!r) return;
    setNote("");
    say(r.team.waiting ? t("There is no connection. This version is sent as soon as the server can be reached.") : t("Sent. The team can get this version now."));
  };
  const get = async () => {
    const r = await act("team_get");
    if (r?.report) return startMerge(r.report, "team");
    if (r) say(r.changes?.length ? t("Changes that came in: {0}. Undo takes them back.", r.changes.length) : t("There is nothing new."));
  };
  const unlink = async () => {
    if (await confirm(t("This copy will not get or send changes any more. The project on the server stays. Continue?"), t("Disconnect"), t("Cancel"))) await act("team_unlink");
  };
  return (
    <>
      <div className="line tight">
        <i className={`state ${team.offline ? "off" : team.state === "up_to_date" ? "good" : "wait"}`} />
        <span className="grow">
          <b>{team.offline ? t("Offline") : t(STATE[team.state])}</b>{" "}
          <span className="small muted">
            {team.offline ? t("All work goes on. The changes are sent later.") : newer && newest ? t("Version {0} of {1}, {2}", newest.n, newest.author, when(newest.at)) : t("Your work comes from version {0}", team.link!.base)}
          </span>
        </span>
        {newer && <button className="main" disabled={team.offline} onClick={get}>{t("Get changes")}</button>}
        <button className="soft" title={t("This copy will not get or send changes any more.")} onClick={unlink}>{t("Disconnect")}</button>
      </div>
      {team.state === "set_back" && <p className="small warn">{t("The server was set back to an older backup. Disconnect this project and share it again.")}</p>}
      {team.waiting && <p className="small">{t("A version waits to be sent.")}</p>}
      {team.project?.role === "read" ? <p className="small muted">{t("You can look at this project but not send changes.")}</p> : dirty && (
        <form className="line tight" onSubmit={send}>
          <input aria-label={t("What did you change?")} placeholder={t("What did you change?")} maxLength={500} value={note} onChange={(e) => setNote(e.target.value)} />
          <button className={newer ? "soft" : "main"} disabled={newer && !team.offline} title={newer ? t("Get the changes first") : undefined}>{t("Send changes")}</button>
        </form>
      )}
      <Missing team={team} />
    </>
  );
}

function Missing({ team }: { team: TeamState }) {
  const all = team.missing ?? [];
  if (!all.length) return null;
  const add = async () => {
    const path = await chooseFile("open", t("The same file from your teammate"), [{ name: "STEP", extensions: ["step", "stp"] }]);
    if (path && (await act("team_file", { path }))) say(t("The file is here now."));
  };
  return (
    <details className="missing">
      <summary className="warn">{t("Files that are not on this computer: {0}", all.length)}</summary>
      <p className="small muted">{t("Files are never sent to the server. Ask a teammate for them, or connect the parts folder.")}</p>
      <ul className="small">{all.map((m) => <li key={m.sha256 ?? m.component}>{m.name} <span className="muted">{m.component ? t("component {0} is not in the library", m.component) : m.part}</span></li>)}</ul>
      <div className="line">{all.some((m) => m.sha256) && <button className="soft" onClick={add}>{t("Add a STEP file")}</button>}{all.some((m) => m.component) && <button className="soft" onClick={() => set({ dialog: "parts" })}>{t("Parts folder")}</button>}</div>
    </details>
  );
}

function VersionLine({ v, more }: { v: Version; more?: ReactNode }) {
  return <><span className="cut">{v.note || <span className="muted">{t("without a note")}</span>}</span><small className="muted">{v.n} · {v.author} · {when(v.at)}{more}</small></>;
}

function History({ versions, base }: { versions: Version[]; base: number }) {
  const [n, setN] = useState(last.n);
  const [changes, setChanges] = useState<Change[] | null>(null);
  const at = versions.find((v) => v.n === n);
  last.n = n;
  const pair = { a: { shared: (n ?? 1) - 1 }, b: { shared: n } };
  useEffect(() => {
    if (!at || at.n === 1) return;
    let live = true;
    setChanges(null);
    void attempt(async () => {
      const c = await call<Comparison>("compare", pair);
      if (live) setChanges(c.changes);
    });
    return () => void (live = false);
  }, [at?.n]);
  const restore = async () => {
    const r = await attempt(async () => (await take(await call("shared_restore", { shared: n })), true));
    if (r) (set({ dialog: null }), say(t("The version is back. Undo brings the newer state back.")));
  };
  return (
    <div className="split short">
      <div className="list" role="listbox" aria-label={t("History")}>
        {versions.map((v) => <button key={v.n} role="option" aria-selected={v.n === n} onClick={() => setN(v.n)}><VersionLine v={v} more={v.n === base && ` · ${t("you work from this one")}`} /></button>)}
      </div>
      {!at ? <p className="hint">{t("Choose a version to see what it changed.")}</p> : (
        <div className="about">
          <div className="scroll">{at.n === 1 ? <p className="muted">{t("With this version the project was shared.")}</p> : changes ? <Changes list={changes} /> : <i className="busy" />}</div>
          <div className="line">
            <button className="soft" disabled={!changes?.length || at.n === 1} onClick={() => show3d(pair.a, pair.b, `${at.n} · ${at.author}`, "team")}><Icon name="cube" />{t("Show in 3D")}</button>
            <span className="grow" />
            <button className="soft" title={t("Puts this version into your project. You can send it as a new version.")} onClick={restore}>{t("Bring back this version")}</button>
          </div>
        </div>
      )}
    </div>
  );
}

const roles = (list: (Role | "")[]) => list.map((r) => [r, r ? t(ROLE[r]) : t("no access")] as const);

function Members({ team }: { team: TeamState }) {
  const project = team.project!;
  const manage = project.role === "manage";
  const [people, setPeople] = useState<{ id: string; name: string; login: string }[]>([]);
  useEffect(() => void (manage && admin("people", { project: team.link!.project }).then((p) => p && setPeople(p))), [manage]);
  const give = async (user: string | null, role: Role | "") => {
    await admin("member_set", { project: team.link!.project, user, role: role || null });
    await act("team");
  };
  const others = people.filter((p) => !project.members.some((m) => m.id === p.id));
  const remove = async () => {
    if (!(await confirm(t("Move the project to the trash of the server? Copies on computers stay."), t("Move to trash"), t("Cancel")))) return;
    await admin("project_delete", { project: team.link!.project });
    await act("team_unlink");
  };
  return (
    <div className="grid1 short">
      <Row name={t("Everyone of the team")}>{manage ? <Pick label={t("Everyone of the team")} value={project.everyone ?? ""} onChange={(r) => give(null, r)} options={roles(["", "read", "edit"])} /> : <span>{project.everyone ? t(ROLE[project.everyone]) : t("no access")}</span>}</Row>
      {project.members.map((m) => <Row key={m.id} name={m.name}>{manage ? <Pick label={m.name} value={m.role} onChange={(r) => give(m.id, r)} options={roles(["", "read", "edit", "manage"])} /> : <span>{t(ROLE[m.role])}</span>}</Row>)}
      {manage && others.length > 0 && <Row name={t("Add a person")}><Pick label={t("Add a person")} value="" onChange={(id) => id && give(id, "edit")} options={[["", t("Choose…")], ...others.map((p) => [p.id, `${p.name} (${p.login})`] as const)]} /></Row>}
      {manage && <div className="line"><span className="grow" /><button className="soft danger" onClick={remove}><Icon name="trash" />{t("Delete on the server")}</button></div>}
    </div>
  );
}

function Share() {
  const [everyone, setEveryone] = useState<Role | "">("edit");
  const share = async () => {
    if (await act("team_share", { note: "", everyone: everyone || null })) say(t("The project is shared."));
  };
  return (
    <div className="provider grid1">
      <p><b>{s.state!.document.name}</b> <span className="muted">{t("is only on this computer.")}</span></p>
      <div className="line tight"><span className="muted">{t("Everyone of the team")}</span><span className="grow"><Pick label={t("Everyone of the team")} value={everyone} onChange={setEveryone} options={roles(["edit", "read", ""])} /></span><button className="main" onClick={share}>{t("Share this project")}</button></div>
    </div>
  );
}

function Projects({ here }: { here?: string }) {
  const [all, setAll] = useState<{ projects: Shared[]; trash: Shared[] } | null>(null);
  const read = () => attempt(async () => setAll(await call("team_projects")));
  useEffect(() => {
    read();
    // Teammates share projects while the list is open. Without a connection the last list stays
    const again = setInterval(() => call<typeof all>("team_projects").then(setAll, () => {}), 5000);
    return () => clearInterval(again);
  }, [here]);
  const open = async (project: string) => {
    if (!(await mayLeave())) return;
    const r = await attempt(async () => (await take(await call("team_open", { project })), true));
    if (!r) return;
    set({ dialog: null });
    // It needs a place on this computer
    await save();
  };
  if (!all) return <i className="busy" />;
  return (
    <div className="list short">
      {!all.projects.length && <p className="muted">{t("Nobody has shared a project with you yet.")}</p>}
      {all.projects.map((p) => <button key={p.id} role="option" aria-selected={p.id === here} disabled={p.id === here} onClick={() => open(p.id)}><b className="cut">{p.name}</b><small className="muted">{t("Version {0} of {1}, {2}", p.newest.n, p.newest.author, when(p.newest.at))} · {t(ROLE[p.role])}</small></button>)}
      {all.trash.length > 0 && <h4>{t("Trash of the server")}</h4>}
      {all.trash.map((p) => <div key={p.id} className="line tight"><span className="grow cut muted">{p.name}</span><button className="soft" onClick={async () => (await admin("project_restore", { project: p.id }), await read())}>{t("Bring back")}</button></div>)}
    </div>
  );
}

/** Who changed one of these items; nothing for a project that is not shared */
export function Who({ ids }: { ids: string[] }) {
  const team = useStore((x) => x.team);
  const [list, setList] = useState<Version[]>([]);
  const key = ids.join();
  const n = team?.newest?.n ?? 0;
  const shared = !!team?.link;
  useEffect(() => {
    let live = true;
    if (shared) void call<Version[]>("team_who", { ids }).then((l) => live && setList(l), () => {});
    else setList([]);
    return () => void (live = false);
  }, [key, n, shared]);
  if (!list.length) return null;
  return (
    <section>
      <h3>{t("Changed by")}</h3>
      <ul className="who small">{list.map((v) => <li key={v.n}><b>{v.author}</b> <span className="muted">{when(v.at)}</span>{v.note && <p>{v.note}</p>}</li>)}</ul>
    </section>
  );
}
