/** The connection for Claude and other MCP programs: what they do now, their proposal, their questions to the window, and the settings */
import { useEffect, useState } from "react";
import { call } from "./api";
import { error, t } from "./i18n";
import { Check, Icon, Pick, Row, Text } from "./parts";
import { attempt, decide, edgeOf, faceOf, instanceAt, leavesUnder, mark, readOffer, s, saveSettings, selection, set, shapes, showProposal, take, useStore, viewport } from "./store";
import type { McpJob, McpState, SceneData, State } from "./types";

const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
/** The person holds an item with the mouse; a new scene would take it out of the hand */
const free = async () => {
  while (viewport.view?.gizmo.dragging) await pause(50);
};

/** Shows a change that did not come from this window */
async function arrive(m: McpState, fresh: McpState["changes"]) {
  await free();
  if (fresh.length || m.project !== s.state!.project || m.revision !== s.state!.revision) {
    const state = await call<State>("state");
    const now = s.state!;
    if (state.project !== now.project || state.revision !== now.revision) await take(state, true);
    else if (state.dirty !== now.dirty || state.path !== now.path) set({ state });
  }
  if (fresh.some((c) => c.kind === "proposal")) {
    await readOffer();
    if (s.preview) await showProposal(!!s.offer);
  }
}

/** A picture of the project or of the proposal. The view of the person is the same after it, and nothing is drawn between. */
async function picture(job: McpJob) {
  const scene: SceneData = job.proposal ? (await call("proposal_scene")).scene : await call("scene");
  const wanted = scene.leaves.map((l) => !job.item || l.path.includes(job.item) || scene.shapes[l.shape]!.origin.part === job.item);
  if (job.item && !scene.leaves.some((l, i) => wanted[i] && !l.hidden && scene.shapes[l.shape]!.key)) throw "this item has nothing to show; it is hidden or has no shape";
  const bodies = await shapes(scene);
  await free();
  const view = viewport.view!;
  const shown = job.alone ? { ...scene, leaves: scene.leaves.map((l, i) => ({ ...l, hidden: l.hidden || !wanted[i] })) } : scene;
  const png = view.aside(shown, new Map([...s.bodies, ...bodies]), () => view.picture(job.from!, job.item ? wanted : null, job.width!, job.height!));
  mark();
  return { png };
}

/** What the person has selected, with names that a model can use */
function selected() {
  const items = selection().flatMap((path) => {
    const at = instanceAt(path);
    return at ? [{ id: at.instance.id, name: at.instance.name, source: at.instance.source, in: at.assembly.name }] : [];
  });
  const faces = s.picks.flatMap((p) => {
    const face = faceOf(p);
    if (!face) return [];
    const m = viewport.view!.matrix(p.leaf).elements;
    const way = (q: number[]) => [0, 1, 2].map((i) => Math.round((m[i]! * q[0]! + m[i + 4]! * q[1]! + m[i + 8]! * q[2]!) * 1e4) / 1e4);
    const flat = face.surface === "plane";
    return [{ item: s.scene.leaves[p.leaf]!.name, surface: face.surface, point_mm: p.point.map((x) => Math.round(x * 1e3) / 1e3), ...(flat ? { normal: way(face.normal), area_mm2: face.area } : face.surface === "cylinder" ? { axis: way(face.axis), radius_mm: face.radius, hole: face.hole } : {}) }];
  });
  const first = s.selected ? leavesUnder(s.selected)[0] : undefined;
  const edges = first === undefined ? [] : s.edges.flatMap((e) => edgeOf(first, e) ?? []).map(({ curve, start, end, radius }) => ({ curve, start, end, radius }));
  const part = items[0]?.source.type === "part" ? s.state!.document.parts.find((p) => p.id === (items[0]!.source as { id: string }).id) : undefined;
  const step = s.sketch?.feature ?? s.feature;
  return { items, faces, edges_in_the_part: edges, step: part?.features.find((f) => f.id === step)?.name ?? null };
}

async function answer(job: McpJob) {
  const work = async () => (job.kind === "picture" ? picture(job) : selected());
  const reply = await work().then((answer) => ({ answer }), (e) => ({ error: String(e instanceof Error ? e.message : e) }));
  await call("mcp_answer", { id: job.id, ...reply });
}

let listening = false;
/** Waits for the core as long as the connection is on */
async function listen() {
  if (listening) return;
  listening = true;
  let [seen, shown] = [-1, -1];
  while (s.settings?.mcp) {
    try {
      const m = await call<McpState & { jobs: McpJob[] }>("mcp_wait", seen < 0 ? {} : { seen });
      const fresh = shown < 0 ? [] : m.changes.filter((c) => c.seq > shown);
      seen = shown = m.seq;
      set({ mcp: m });
      await arrive(m, fresh);
      for (const job of m.jobs) await answer(job);
    } catch {
      await pause(1000);
    }
  }
  set({ mcp: null });
  listening = false;
}

/** Tools that only read, so the line does not say that something changes */
const READS = /^(guide|overview|get_|list_|find_|search|check|picture|analysis|measure|selection|read|show)/;
const whoIs = (name: string) => (/claude/i.test(name) ? "Claude" : name);

/** One quiet line in the bar while a client works. It stays a moment after a call, so it does not blink between two of them. */
export function Working() {
  const mcp = useStore((x) => x.mcp);
  const [shown, setShown] = useState<{ who: string; tool: string; subject: string | null } | null>(null);
  const call_ = mcp?.active ?? null;
  const last = mcp?.last;
  useEffect(() => {
    const now = call_ ?? (last && Date.now() / 1000 - last.at < 4 ? last : null);
    if (now) setShown(now);
    if (call_) return;
    const end = setTimeout(() => setShown(null), 4000);
    return () => clearTimeout(end);
  }, [call_?.tool, call_?.subject, last?.at, last?.tool, last?.subject]);
  if (!shown) return null;
  const who = whoIs(shown.who);
  return <span className="works-now cut" role="status"><i /><b>{READS.test(shown.tool) ? t("{0} is looking", who) : t("{0} is editing", who)}</b>{shown.subject && <span className="cut">{shown.subject}</span>}</span>;
}

/** Over the viewport: the proposal that waits */
export function McpBar() {
  const on = useStore((x) => !!x.settings?.mcp && !!x.state);
  const proposal = useStore((x) => x.offer);
  const preview = useStore((x) => !!x.preview);
  useEffect(() => void (on && listen()), [on]);
  if (!on || !proposal) return null;
  return (
      <div className="offer" role="status">
        <b>{t("{0} proposes", whoIs(proposal.by))}</b>
        <ul>{proposal.changes.slice(-4).map((c, i) => <li key={i} className="cut" title={c}>{c}</li>)}</ul>
        {proposal.changes.length > 4 && <small className="muted">{t("{0} changes", proposal.changes.length)}</small>}
        <div className="line">
          <button className="soft" onClick={() => showProposal(!preview)}>{preview ? t("Show project") : t("Preview")}</button>
          <button className="soft" onClick={() => decide("reject")}>{t("Discard")}</button>
          <button className="main" onClick={() => decide("accept")}>{t("Accept")}</button>
        </div>
      </div>
  );
}

function Copy({ name, text, big }: { name: string; text: string; big?: boolean }) {
  const [done, setDone] = useState(false);
  const copy = () => attempt(async () => {
    await navigator.clipboard.writeText(text);
    setDone(true);
    setTimeout(() => setDone(false), 2000);
  });
  if (big) return <button className="main" onClick={copy}><Icon name={done ? "check" : "copy"} />{done ? t("Copied") : name}</button>;
  return (
    <div className="copy">
      <div className="line"><span className="grow">{name}</span><button className="soft" onClick={copy}>{done ? t("Copied") : t("Copy")}</button></div>
      <pre>{text}</pre>
    </div>
  );
}

/** The person gives this to Claude Code, and Claude Code does the rest */
const prompt = (command: string, guide: string) => [
  t("Connect yourself to FRCDesign, the robot CAD program that is open on this computer. Do these steps in this order:"),
  `1. ${t("Run: {0}", command)}`,
  `   ${t("If the name exists already, run “claude mcp remove --scope user frcdesign” first and then the same command again.")}`,
  `2. ${t("Run “claude mcp list”. “frcdesign” must be connected. If it is not, tell me to open FRCDesign and to switch on Settings > Claude.")}`,
  `3. ${t("Ask me if you may add “mcp__frcdesign” to “permissions.allow” in ~/.claude/settings.json, so you do not ask for each step. Change it only after my yes.")}`,
  `4. ${t("Read the map of the tools: {0}. It shows the fast way: “guide”, “overview”, then many changes in one “batch”.", guide)}`,
  `5. ${t("Tell me to start a new session with /exit and “claude -c”, because the new tools are there only after that. Then I tell you what to build.")}`,
].join("\n");

export function McpSettings() {
  const settings = useStore((x) => x.settings!);
  const mcp = useStore((x) => x.mcp);
  const [setup, setSetup] = useState<{ command: string; desktop: string; guide: string; moves: boolean } | null>(null);
  useEffect(() => void (settings.mcp && call("mcp_setup").then(setSetup)), [settings.mcp]);
  const names = [...new Set(mcp?.clients.map(whoIs))];
  return (
    <>
      <header><h3 className="grow">Claude</h3></header>
      <p className="muted">{t("Claude works in the open project with your own Claude account. The project data that it reads goes to its provider.")}</p>
      <Check value={settings.mcp} onChange={(on) => saveSettings({ ...s.settings!, mcp: on })}>{t("Claude may work in the open project")}</Check>
      {settings.mcp && (
        <>
          <div className="connect">
            <span className={`state ${names.length ? "good" : mcp?.error ? "" : "wait"}`} />
            <span className={`grow ${mcp?.error ? "err" : ""}`}>{mcp?.error ? error(mcp.error) : names.length ? t("connected: {0}", names.join(", ")) : t("ready, nobody is connected")}</span>
            {setup && <Copy big name={t("Copy the prompt")} text={prompt(setup.command, setup.guide)} />}
          </div>
          <p className="small muted">{t("Paste the prompt into Claude Code. It connects itself and tells you what to do then.")}</p>
          {setup?.moves && <p className="warn small">{t("Move FRCDesign to the folder Applications first. The path in these texts does not stay the same.")}</p>}
          <Row name={t("Changes")}>
            <Pick value={settings.mcp_ask ? "ask" : "direct"} onChange={(v) => saveSettings({ ...s.settings!, mcp_ask: v === "ask" })} options={[["direct", t("go into the project directly")], ["ask", t("ask me first")]]} />
          </Row>
          <h4>{t("What Claude should always know")}</h4>
          <Text area label={t("What Claude should always know")} value={settings.memory} onChange={(memory) => saveSettings({ ...s.settings!, memory })} placeholder={t("For example: our team has a router for 6 mm aluminium and prints PETG")} />
          {setup && (
            <details>
              <summary>{t("Other ways to connect")}</summary>
              <Copy name={t("For Claude Code: run this once in a terminal")} text={setup.command} />
              <Copy name={t("For Claude Desktop: Settings > Developer > Edit Config, then start Claude again")} text={setup.desktop} />
            </details>
          )}
        </>
      )}
    </>
  );
}
