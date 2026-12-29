/** The connection for Claude and other MCP programs: what they did, their proposal, their questions to the window, and the settings */
import { useEffect, useState } from "react";
import { call } from "./api";
import { t } from "./i18n";
import { Check, Pick, Row } from "./parts";
import { attempt, decide, edgeOf, faceOf, follow, instanceAt, leavesUnder, mark, s, saveSettings, say, selection, set, shapes, showProposal, take, useStore, viewport } from "./store";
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
  const last = fresh.at(-1);
  if (!last) return;
  if (fresh.some((c) => c.kind === "proposal")) {
    await follow();
    if (s.preview) s.assistant?.proposal ? await showProposal(true) : await showProposal(false);
  }
  say(`${last.who}: ${last.text}${fresh.length > 1 ? ` (+${fresh.length - 1})` : ""}`);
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

/** Over the viewport: who is connected, and the proposal that waits */
export function McpBar() {
  const on = useStore((x) => !!x.settings?.mcp && !!x.state);
  const mcp = useStore((x) => x.mcp);
  const proposal = useStore((x) => x.assistant?.proposal);
  const preview = useStore((x) => !!x.preview);
  useEffect(() => void (on && listen()), [on]);
  if (!on) return null;
  if (proposal?.by)
    return (
      <div className="offer" role="status">
        <b>{t("{0} proposes", proposal.by)}</b>
        <ul>{proposal.changes.slice(-4).map((c, i) => <li key={i} className="cut" title={c}>{c}</li>)}</ul>
        {proposal.changes.length > 4 && <small className="muted">{t("{0} changes", proposal.changes.length)}</small>}
        <div className="line">
          <button className="soft" onClick={() => showProposal(!preview)}>{preview ? t("Show project") : t("Preview")}</button>
          <button className="soft" onClick={() => decide("reject")}>{t("Discard")}</button>
          <button className="main" onClick={() => decide("accept")}>{t("Accept")}</button>
        </div>
      </div>
    );
  if (!mcp?.clients.length) return null;
  return <p className="guest small" title={t("Connected through MCP")}><i className="status verified" />{mcp.clients.join(", ")}{mcp.last && <span className="muted"> {mcp.last.tool}</span>}</p>;
}

function Copy({ name, text }: { name: string; text: string }) {
  const [done, setDone] = useState(false);
  const copy = () => attempt(async () => {
    await navigator.clipboard.writeText(text);
    setDone(true);
    setTimeout(() => setDone(false), 2000);
  });
  return (
    <div className="copy">
      <div className="line"><span className="grow">{name}</span><button className="soft" onClick={copy}>{done ? t("Copied") : t("Copy")}</button></div>
      <pre>{text}</pre>
    </div>
  );
}

export function McpSettings() {
  const settings = useStore((x) => x.settings!);
  const mcp = useStore((x) => x.mcp);
  const [setup, setSetup] = useState<{ command: string; desktop: string; moves: boolean } | null>(null);
  useEffect(() => void (settings.mcp && call("mcp_setup").then(setSetup)), [settings.mcp]);
  const last = mcp?.last;
  return (
    <>
      <h4>{t("Connection for Claude (MCP)")}</h4>
      <Check value={settings.mcp} onChange={(on) => saveSettings({ ...s.settings!, mcp: on })}>{t("Claude and other programs on this computer may work in the open project")}</Check>
      <p className="small muted">{t("You use your own Claude account in Claude Code or Claude Desktop; no API key is necessary here. The project data that Claude reads goes to its provider.")}</p>
      {settings.mcp && (
        <>
          <Row name={t("Changes")}>
            <Pick value={settings.mcp_ask ? "ask" : "direct"} onChange={(v) => saveSettings({ ...s.settings!, mcp_ask: v === "ask" })} options={[["direct", t("go into the project directly")], ["ask", t("ask me first")]]} />
          </Row>
          <Row name={t("State")}>
            <span className={mcp?.error ? "err" : ""}>{mcp?.error ?? (mcp?.clients.length ? t("connected: {0}", mcp.clients.join(", ")) : mcp?.on ? t("ready, nobody is connected") : "…")}</span>
          </Row>
          {last && <Row name={t("Last call")}><span className={last.failed ? "warn" : ""}>{last.who}: {last.tool}, {new Date(last.at * 1000).toLocaleTimeString()}</span></Row>}
          {setup?.moves && <p className="warn small">{t("Move FRCDesign to the folder Applications first. The path in these texts does not stay the same.")}</p>}
          {setup && <Copy name={t("For Claude Code: run this once in a terminal")} text={setup.command} />}
          {setup && <Copy name={t("For Claude Desktop: Settings > Developer > Edit Config, then start Claude again")} text={setup.desktop} />}
        </>
      )}
    </>
  );
}
