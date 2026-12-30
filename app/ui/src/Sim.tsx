/** The simulation screen: the drawn robot on the field of the season */
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { call, chooseFile, raw } from "./api";
import { Chart } from "./Chart";
import { number, t } from "./i18n";
import { type Entry, openMenu } from "./Menu";
import { Check, Icon, Num, Pick, Row, Text } from "./parts";
import "./sim.css";
import { ACTIONS, type Action, type Controls, Hands, isSony, keyName, loadControls, padName, positions, saveControls, standard } from "./simInput";
import { FORCES } from "./shots";
import { SimSound } from "./simSound";
import { type CameraMode, SimView } from "./simView";
import { attempt, run, s, say, set, useStore } from "./store";
import type { Alliance, Mechanism, SimAbout, SimField, SimLink, SimMechanism, SimPoint, SimRole, SimShot, SimStart, SimState } from "./types";

type Options = { field: string | null; alliance: Alliance; start: number; timed: boolean; opponent: "none" | "still" | "push"; borrow: boolean; follow: boolean; touch: boolean; arrows: boolean; path: boolean; forces: boolean; card: boolean; map: boolean; camera: CameraMode; collects: boolean; sound: boolean; volume: number; screen: boolean };
type FieldInfo = Pick_<SimField, "id" | "name" | "season" | "starts" | "size"> & { timed: boolean };
type Pick_<T, K extends keyof T> = { [P in K]: T[P] };
type ChangePoints = (change: (points: SimPoint[]) => SimPoint[]) => Promise<unknown>;
type Mode = "load" | "ready" | "run" | "pause";
type Tab = "match" | "robot" | "controls" | "auto" | "program" | "graphs";

const NAME = "simulation";
const FIRST: Options = { field: null, alliance: "blue", start: 0, timed: false, opponent: "none", borrow: true, follow: false, touch: false, arrows: false, path: true, forces: false, card: true, map: false, camera: "follow", collects: false, sound: true, volume: 0.5, screen: false };
function loadOptions(): Options {
  try {
    return { ...FIRST, touch: matchMedia("(pointer: coarse)").matches, ...JSON.parse(localStorage.getItem(NAME) ?? "{}") };
  } catch {
    return FIRST;
  }
}

/** Head with the state, then the places of the pieces */
function open(data: ArrayBuffer): [SimState, Float32Array] {
  const size = new DataView(data).getUint32(0, true);
  return [JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, size))), new Float32Array(data, 4 + size)];
}

export const openSimulation = (on: boolean) => {
  if (on && (s.sketch || s.preview)) return say(t("Finish the sketch or the proposal first."));
  set({ driving: on });
};

const WARNINGS: Record<string, string> = {
  tipped: "The robot fell over", tipping: "The robot is tipping", brownout: "Brownout: the motors are off", low_battery: "The battery voltage is low", slipping: "The wheels slip",
  stuck: "The robot does not move", outside_zone: "This shot does not count from here",
};
const ROLES: [SimRole, string][] = [
  ["intake", "Intake roller"], ["deploy", "Moves the intake out"], ["feeder", "Feeds the shooter"], ["shooter", "Shooter wheels"], ["hood", "Angle of the shot"], ["turret", "Turret"], ["climber", "Climber"],
  ["position", "Goes to positions"], ["spin", "Only turns"],
];
const roleName = (r: SimRole) => t(ROLES.find(([x]) => x === r)![1]);
const clock = (seconds: number) => `${Math.floor(Math.max(0, Math.ceil(seconds)) / 60)}:${String(Math.max(0, Math.ceil(seconds)) % 60).padStart(2, "0")}`;

/** Changes of the settings of a mechanism, one after the other, so that no quick change is lost */
let changes: Promise<unknown> = Promise.resolve();
const putSim = (id: string, change: object | ((old: Record<string, any>) => object)) =>
  (changes = changes.then(() => {
    const m = s.state!.document.mechanisms.find((x) => x.id === id);
    return m && run({ do: "put_mechanism", mechanism: { ...m, sim: { ...m.sim, ...(typeof change === "function" ? change(m.sim ?? {}) : change) } } });
  }));

export function Simulation() {
  const revision = useStore((x) => x.state!.revision);
  const mechanisms = useStore((x) => x.state!.document.mechanisms);
  const scene = useStore((x) => x.scene);
  const [options, setOptions] = useState(loadOptions);
  const [fields, setFields] = useState<FieldInfo[]>([]);
  const [about, setAbout] = useState<SimAbout | null>(null);
  const [start, setStart] = useState<SimStart | null>(null);
  const [state, setState] = useState<SimState | null>(null);
  const [mode, setMode] = useState<Mode>("load");
  const [rate, setRate] = useState(1);
  const [tab, setTab] = useState<Tab | null>("match");
  const [controls, setControls] = useState(loadControls);
  const [replay, setReplay] = useState<number | null>(null);
  const [local, setLocal] = useState<SimPoint[]>([]);
  const [error_, setError] = useState<string | null>(null);
  const [fps, setFps] = useState(0);
  const [shot, setShot] = useState<SimShot | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const view = useRef<SimView | null>(null);
  const hands = useRef<Hands | null>(null);
  const sound = useRef<SimSound | null>(null);
  /** The field is in the window */
  const [seen, setSeen] = useState(false);
  const drive = mechanisms.find((m) => m.id === about?.drive);
  const auto: SimPoint[] = drive ? (drive.sim?.auto ?? []) : local;
  const [playing, setPlaying] = useState(false);
  // The loop reads the newest values from here
  const now = useRef({ mode, rate, start, replay, options, playing, turn: 0 });
  Object.assign(now.current, { mode, rate, start, replay, options, playing });

  const change = (o: Partial<Options>) => {
    const next = { ...options, ...o };
    setOptions(next);
    try {
      localStorage.setItem(NAME, JSON.stringify(next));
    } catch {
      // only a convenience
    }
  };
  const setAuto: ChangePoints = (change) => (drive ? putSim(drive.id, (old) => ({ auto: change(old.auto ?? []) })) : (setLocal(change), Promise.resolve(null)));

  const queue = useRef<Promise<void>>(Promise.resolve());
  const again = async () => {
    const mine = ++now.current.turn;
    setMode("load");
    setReplay(null);
    setPlaying(false);
    hands.current?.reset();
    sound.current?.reset();
    // One start after the other: two at the same time can end in the wrong order
    const before = queue.current;
    let done = () => {};
    queue.current = new Promise((r) => (done = r));
    await before;
    if (mine !== now.current.turn || !view.current) return done();
    try {
      const list = s.state!.document.mechanisms;
      const points = list.find((m) => m.type === "drivetrain") ? (list.find((m) => m.type === "drivetrain")!.sim?.auto ?? []) : local;
      const ask = { field: options.field, borrow: options.borrow };
      const robot = await call<SimAbout>("sim_robot", ask);
      const made = await call<SimStart>("sim_start", { ...ask, alliance: options.alliance, start: options.start, timed: options.timed, opponent: options.opponent, auto: points, drive_path: options.follow, values: s.values });
      if (mine !== now.current.turn || !view.current) return;
      setAbout(robot);
      setStart(made);
      setState(made.state);
      setError(null);
      setShot(null);
      view.current.show(made, options.alliance, s.scene, s.bodies);
      const [first, pieces] = open(await raw("sim_step", { input: {}, seconds: 0 }));
      if (mine !== now.current.turn || !view.current) return;
      view.current.update(first, pieces);
      if (now.current.options.map) void colour.current();
      view.current.points(made.state.robots[0]!.at.slice(0, 2) as [number, number], points, 0);
      await view.current.warm();
      if (mine !== now.current.turn || !view.current) return;
      setSeen(true);
      setMode(first.linked ? "run" : "ready");
    } catch (e) {
      if (mine === now.current.turn) (setMode("ready"), setError(String(e)));
    } finally {
      done();
    }
  };
  /** The floor shows from where a shot goes in */
  const colour = useRef(async () => {
    const { start, options } = now.current;
    const rows = await call<number[][]>("sim_map").catch(() => []);
    if (now.current.start === start && start) view.current?.shots.map(rows, start.field, options.alliance);
  });
  const restart = useRef(again);
  restart.current = again;

  useEffect(() => {
    call<FieldInfo[]>("sim_fields").then(setFields);
    const v = (view.current = new SimView(box.current!));
    const h = (hands.current = new Hands(controls));
    const noise = (sound.current = new SimSound());
    v.onRestored = () => void restart.current();
    // For the tests
    Object.assign(window, { simulation: { view: v, hands: h, state: () => shown } });
    let [live, busy, late, last, frames, since, told] = [true, false, false, performance.now(), 0, performance.now(), 0];
    let shown: SimState | null = null;
    let newest: SimShot | null = null;
    let sent = 0;
    // In seconds of the simulation: the time of the person, what the core was asked for, and the picture. The picture is behind by
    // the time that an answer needs, so it always lies between two states and moves evenly at any number of pictures in a second.
    let [clock, asked, seen, behind] = [0, 0, 0, 0];
    const wrong = (turn: number) => (e: unknown) => live && turn === now.current.turn && (setMode("pause"), setPlaying(false), setError(String(e)));
    const ask = () => {
      const { mode, start, replay, turn, playing } = now.current;
      if (!live || !start) return;
      // The keys are not read while an answer is awaited, or a short press would be lost
      if (busy) return void (late = true);
      // More pictures than this need no more answers: they show what lies between two of them
      if (performance.now() - sent < 4) return;
      sent = performance.now();
      h.collects = now.current.options.collects;
      h.full = !!shown && start.robot.capacity > 0 && shown.held >= start.robot.capacity;
      const { input, pad } = h.read(start.robot, chosen());
      if (playing) {
        // The next picture of the recording, a little before its time
        if (v.newest > clock + 0.05) return;
        busy = true;
        return void raw("sim_replay", { t: v.newest + 0.001 }).then((data) => {
          if (!live || turn !== now.current.turn || !now.current.playing) return;
          const [old, pieces] = open(data);
          if (old.t <= v.newest) return void (setPlaying(false), setReplay(old.t));
          v.feed(old, pieces);
          if (performance.now() - told > 60) ((told = performance.now()), setState(old), setReplay(old.t));
        }).catch(wrong(turn)).finally(() => (busy = false));
      }
      if (mode !== "run" || replay !== null) return;
      busy = true;
      late = false;
      const seconds = Math.max(0, clock - asked);
      raw("sim_step", { input, seconds, pad, way: now.current.options.path && (input.aim || input.shoot) ? "aim" : null }).then((data) => {
        if (!live || turn !== now.current.turn) return;
        const [state, pieces] = open(data);
        asked = state.t + state.rest;
        // A robot program has its own clock
        if (state.linked) clock += Math.abs(asked - clock) > 0.1 ? asked - clock : (asked - clock) * 0.1;
        if (now.current.replay === null) v.feed(state, pieces);
        const old = shown;
        shown = state;
        noise.hear(state, start.robot);
        if (!old || state.way !== old.way) restartPoints(state);
        newest = state.shots?.at(-1) ?? newest;
        // The numbers do not need each picture
        if (performance.now() - told > 90 || state.over) ((told = performance.now()), setState(state), setShot(newest && { ...newest, way: [] }));
        if (state.over && !old?.over) setMode("pause");
      }).catch(wrong(turn)).finally(() => ((busy = false), late && ask()));
    };
    // Without a limit the next picture starts as soon as the graphics card has finished the last one, also between two pictures
    // of the screen. Messages have no shortest time, but they need the fence: work would pile up in front of the graphics card.
    const gl = v.renderer.getContext() as WebGL2RenderingContext;
    const { port1, port2 } = new MessageChannel();
    let fence: WebGLSync | null = null;
    let since_ = 0;
    const next = () => {
      const { mode, playing, options } = now.current;
      if (options.screen || document.hidden || (mode !== "run" && !playing)) return void requestAnimationFrame(frame);
      port2.postMessage(0);
    };
    port1.onmessage = () => {
      if (!live) return;
      if (fence && !gl.isContextLost() && performance.now() - since_ < 100) {
        const done = gl.clientWaitSync(fence, 0, 0);
        if (done === gl.TIMEOUT_EXPIRED) return void port2.postMessage(0);
      }
      frame(performance.now());
    };
    const frame = (time: number) => {
      if (!live) return;
      const seconds = Math.min(0.1, Math.max(0, (time - last) / 1000));
      last = Math.max(last, time);
      const { mode, rate, start, replay, playing } = now.current;
      if (mode === "load") [newest, shown, clock, asked, seen, behind] = [null, null, 0, 0, 0, 0];
      else if (start) {
        if (playing || replay !== null) {
          if (!playing || v.newest < clock - 0.5 || v.newest > clock + 0.5) clock = v.newest;
          else clock = Math.min(clock + seconds * rate, v.newest + 0.03);
          if (playing) v.at(clock);
          seen = 0;
        } else {
          if (clock < asked || clock > asked + 0.5) clock = asked;
          // A core that cannot follow makes the time slower, and not the way of the picture longer
          if (mode === "run" && clock - v.newest < 0.15) clock += seconds * rate;
          const need = clock - v.newest;
          behind = need > behind ? Math.min(need, 0.15) : behind + (need - behind) * Math.min(1, seconds * 0.5);
          seen = Math.min(v.newest, Math.max(seen, mode === "run" ? clock - behind : seen + seconds * rate));
          v.at(seen);
        }
        ask();
      }
      if (mode !== "run") (noise.still(), ([frames, since] = [0, time]));
      else if ((frames++, time - since > 1000)) {
        setFps(Math.round((frames * 1000) / (time - since)));
        [frames, since] = [0, time];
      }
      v.draw(seconds);
      gl.deleteSync(fence);
      fence = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
      gl.flush();
      since_ = performance.now();
      next();
    };
    const restartPoints = (state: SimState) => {
      const d = s.state!.document.mechanisms.find((m) => m.type === "drivetrain");
      if (d?.sim?.auto?.length) v.points(d.sim.auto.length ? (now.current.start!.state.robots[0]!.at.slice(0, 2) as [number, number]) : null, d.sim.auto, state.way);
    };
    requestAnimationFrame(frame);
    return () => {
      live = false;
      port1.close();
      h.close();
      noise.close();
      v.close();
      call("sim_stop").catch(() => {});
    };
  }, []);

  // Each change reads the scene again; only another look needs another start
  const look = useMemo(() => JSON.stringify([scene.shapes.map((x) => x.key), scene.leaves.map((l) => [l.shape, l.hidden, l.color, l.matrix])]), [scene]);
  const about_ = [options.field, options.alliance, options.start, options.timed, options.opponent, options.borrow, options.follow].join();
  useEffect(() => void restart.current(), [revision, about_, look, local]);
  useEffect(() => {
    if (!view.current) return;
    view.current.watchFrom(options.camera);
    view.current.arrows = options.arrows;
    view.current.shots.show(options.path, options.forces, options.map);
    if (options.map && now.current.start && mode !== "load") void colour.current();
    view.current.turns = !controls.relative;
    view.current.inset = tab && innerWidth > 900 ? (box.current!.parentElement!.querySelector<HTMLElement>(".panel")?.offsetWidth ?? 0) : 0;
  }, [options.camera, options.arrows, options.path, options.forces, options.map, controls.relative, tab]);
  useEffect(() => void (sound.current && (sound.current.volume = options.sound ? options.volume : 0)), [options.sound, options.volume]);
  useEffect(() => {
    if (!hands.current) return;
    hands.current.controls = controls;
    saveControls(controls);
  }, [controls]);

  const toggle = () => {
    if (mode === "load") return;
    if (state?.over) return void restart.current();
    setPlaying(false);
    if (now.current.replay !== null) setReplay(null);
    setMode(mode === "run" ? "pause" : "run");
  };
  const CAMERAS: [CameraMode, string][] = [["follow", t("Follow")], ["station", t("Driver station")], ["top", t("From above")], ["free", t("Free")]];
  const press = useRef<(a: Action) => void>(() => {});
  press.current = (a) => {
    if (a === "pause") toggle();
    if (a === "reset") restart.current();
    if (a === "relative") setControls({ ...controls, relative: !controls.relative });
    if (a === "autointake") change({ collects: !options.collects });
    if (a === "sound") change({ sound: !options.sound });
    if (a === "camera") change({ camera: CAMERAS[(CAMERAS.findIndex(([c]) => c === options.camera) + 1) % 4]![0] });
  };
  useEffect(() => {
    hands.current!.onPress = (a) => press.current(a);
    const leave = (e: KeyboardEvent) => e.key === "Escape" && !hands.current?.listen && !s.dialog && openSimulation(false);
    addEventListener("keydown", leave);
    return () => removeEventListener("keydown", leave);
  }, []);
  useEffect(() => {
    view.current!.onFloor = tab === "auto" && mode !== "run" ? (x, y) => void setAuto((all) => [...all, { x: Math.round(x * 100) / 100, y: Math.round(y * 100) / 100, act: "none" }]) : null;
  }, [tab, mode, drive]);

  const shows: [keyof Options, string][] = [["path", t("Way of the pieces")], ["forces", t("Forces on the piece")], ["card", t("Numbers of the shot")], ["map", t("From where a shot goes in")], ["arrows", t("Speed of the wheels")], ["screen", t("Only as many pictures as the screen shows")]];
  const showing = (): Entry[] => shows.map(([k, name]) => ({ name, icon: "", on: !!options[k], run: () => change({ [k]: !options[k] }) }));
  const menu = useRef<(x: number, y: number) => void>(() => {});
  menu.current = (x, y) => openMenu({ clientX: x, clientY: y }, [
    { name: mode === "run" ? t("Pause") : t("Start"), icon: mode === "run" ? "stop" : "play", run: toggle }, { name: t("Start again"), icon: "undo", run: () => void restart.current() }, null,
    ...CAMERAS.map(([c, name]) => ({ name, icon: "", on: options.camera === c, run: () => change({ camera: c }) })), null, ...showing(),
  ]);
  useEffect(() => void (view.current!.onMenu = (x, y) => menu.current(x, y)), []);

  /** Shows an old moment. While the slider moves only the newest place counts. */
  const wanted = useRef<number | null>(null);
  const seek = async (time: number) => {
    setMode("pause");
    setPlaying(false);
    setReplay(time);
    const waits = wanted.current !== null;
    wanted.current = time;
    if (waits) return;
    await attempt(async () => {
      for (let done: number | null = null; wanted.current !== null && wanted.current !== done; ) {
        const { turn } = now.current;
        const [old, pieces] = open(await raw("sim_replay", { t: (done = wanted.current) }));
        if (turn !== now.current.turn) break;
        view.current?.update(old, pieces);
        setState(old);
      }
    });
    wanted.current = null;
  };
  const play = async () => {
    if (playing) return setPlaying(false);
    const { span } = await call("sim_series", { points: 2 });
    const from = replay ?? span[1];
    await seek(from >= span[1] - 0.05 ? span[0] : from);
    setPlaying(true);
  };

  const field = start?.field;
  const TABS: [Tab, string][] = [["match", t("Match")], ["robot", t("Robot")], ["controls", t("Controls")], ["auto", t("Autonomous")], ["program", t("Program")], ["graphs", t("Graphs")]];
  return (
    <main className="sim" data-mode={mode} onChange={(e) => e.target instanceof HTMLSelectElement && e.target.blur()}>
      <div className="stage" ref={box} data-seen={seen} />
      {!seen && !error_ && <p className="note loading" role="status"><i className="busy" />{t("The field is prepared…")}</p>}
      <nav className="tabs" role="tablist" aria-label={t("Simulation")}>
        {TABS.map(([id, name]) => <button key={id} role="tab" aria-selected={tab === id} onClick={() => setTab(tab === id ? null : id)}>{name}</button>)}
      </nav>
      {tab && (
        <aside className="panel scroll">
          {tab === "match" && <Match {...{ options, change, fields, field, state }} />}
          {tab === "robot" && about && <Robot {...{ about, options, change, drive, mechanisms, field }} />}
          {tab === "controls" && <Keys controls={controls} onChange={setControls} hands={hands} options={options} change={change} />}
          {tab === "auto" && <Auto {...{ auto, setAuto, options, change }} way={state?.way ?? 0} tank={start?.robot.steer === null} />}
          {tab === "program" && start && <Program start={start} onRun={() => setMode("run")} />}
          {tab === "graphs" && <Graphs running={mode === "run"} at={state?.t ?? 0} onSeek={seek} />}
        </aside>
      )}
      {state && start && (
        <>
          <Score state={state} field={start.field} />
          <div className="right-side">
            {options.card && shot && <ShotCard shot={shot} forces={options.forces} />}
            <Hud state={state} start={start} fps={mode === "run" ? fps : null} alliance={options.alliance} />
          </div>
        </>
      )}
      {error_ && <p role="alert" className="note err">{t(error_)}</p>}
      {options.touch && <Touch hands={hands} />}
      <div className="bar">
        <button className="main" disabled={mode === "load"} onClick={toggle}><Icon name={mode === "run" ? "stop" : "play"} />{mode === "run" ? t("Pause") : state?.over ? t("Play again") : mode === "ready" || mode === "load" ? t("Start") : t("Continue")}</button>
        <button className="soft" onClick={() => restart.current()}><Icon name="undo" />{t("Start again")}</button>
        <Pick label={t("Speed of time")} value={String(rate)} onChange={(v) => setRate(+v)} options={[["1", "1×"], ["0.5", "½×"], ["0.25", "¼×"], ["0.1", "⅒×"]]} />
        <span className="group" role="group" aria-label={t("Camera")}>
          {CAMERAS.map(([c, name]) => <button key={c} className="soft" aria-pressed={options.camera === c} onClick={() => change({ camera: c })}>{name}</button>)}
        </span>
        {!!start?.robot.intake && <button className="soft" aria-pressed={options.collects} title={t("The intake runs by itself until the robot is full. It stops while you shoot.")} onClick={() => change({ collects: !options.collects })}>{t("Auto intake")}</button>}
        <button className="soft icon-only" aria-pressed={options.sound} aria-label={t("Sound")} title={t("Sound")} onClick={() => change({ sound: !options.sound })}><Icon name={options.sound ? "sound" : "mute"} /></button>
        <button className="soft" aria-haspopup="menu" onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu({ clientX: r.left, clientY: r.top - 6 }, showing()); }}><Icon name="eye" />{t("Show")}</button>
        {mode !== "run" && state && state.t > 0 && <Timeline at={replay ?? state.t} onSeek={seek} playing={playing} onPlay={() => attempt(play)} />}
      </div>
    </main>
  );

  function chosen(): Record<string, number[]> {
    return Object.fromEntries(s.state!.document.mechanisms.flatMap((m) => (Array.isArray(m.sim?.positions) ? [[m.id, m.sim.positions]] : [])));
  }
}

// ---- over the picture ----------------------------------------------------------------------------------------------------

function Score({ state, field }: { state: SimState; field: SimField }) {
  if (!field.goals.length) return null;
  const side = (a: Alliance, i: 0 | 1) => (
    <div className={`side ${a}`} aria-label={a === "blue" ? t("Blue points") : t("Red points")} data-active={state.active[i]}>
      <b className="num">{state.score[i]}</b><small>{state.active[i] ? t("hub counts") : t("hub is off")}</small>
    </div>
  );
  return (
    <div className="score">
      {side("blue", 0)}
      <div className="time">
        <b className="num">{state.clock < 0 ? clock(state.t) : clock(state.clock)}</b>
        <small>{state.over ? t("The match is over") : state.phase ? `${t(state.phase.name)} ${Math.ceil(state.phase.left)}` : t("Free practice")}</small>
      </div>
      {side("red", 1)}
    </div>
  );
}

function Hud({ state, start, fps, alliance }: { state: SimState; start: SimStart; fps: number | null; alliance: Alliance }) {
  const top = start.robot.wheel_radius ? Math.max(1, state.speed, 5) : 5;
  const full = start.robot.capacity;
  const bar = (value: number, low: number, high: number, tone = "") => <i className="meter"><i className={tone} style={{ width: `${Math.max(0, Math.min(1, (value - low) / (high - low))) * 100}%` }} /></i>;
  const chute = start.field.feeders.findIndex((f) => f.alliance === alliance);
  return (
    <>
      <div className="hud" aria-label={t("Robot")}>
        <div><small>{t("Speed")}</small><b className="num">{number(state.speed, 1)}<i>m/s</i></b>{bar(state.speed, 0, top)}</div>
        <div><small>{t("Battery")}</small><b className="num">{number(state.battery_v, 1)}<i>V</i></b>{bar(state.battery_v, 6, 12.6, state.battery_v < 8 ? "bad" : "good")}</div>
        <div><small>{t("Current")}</small><b className="num">{number(state.supply_a, 0)}<i>A</i></b>{bar(state.supply_a, 0, 300, state.supply_a > 220 ? "bad" : "")}</div>
        {full > 0 && <div><small>{t("Pieces")}</small><b className="num">{state.held}<i>/ {full}</i></b>{bar(state.held, 0, full, "piece")}</div>}
        {chute >= 0 && <div><small>{t("Human player")}</small><b className="num">{state.chute[chute]}</b></div>}
        {state.aim.distance > 0 && <div><small>{t("Distance to the hub")}</small><b className="num">{number(state.aim.distance, 1)}<i>m</i></b><small className={state.aim.ready ? "ok" : state.aim.possible ? "" : "warn"}>{state.aim.ready ? t("aimed") : state.aim.possible ? t("in range") : t("out of range")}</small></div>}
        {state.counts.shots > 0 && <div><small>{t("Hits")}</small><b className="num">{state.counts.scored + state.counts.wasted}<i>/ {state.counts.shots}</i></b></div>}
        {fps !== null && <div className="fps"><small>{t("Pictures")}</small><b className="num">{fps}<i>/s</i></b></div>}
      </div>
      <div className="warnings" role="status">
        {state.warnings.map((w) => <span key={w} data-warning={w} className={w === "tipped" || w === "brownout" ? "bad" : ""}>{t(WARNINGS[w] ?? w)}{w === "outside_zone" && start.field.zone_rule ? ` (${start.field.zone_rule})` : ""}</span>)}
        {state.hanging && <span className="good">{state.level === null ? t("The hook holds") : t("Climbed: {0}", t(start.field.climbs[0]?.levels[state.level]?.name ?? ""))}</span>}
      </div>
    </>
  );
}

/** The newest shot in numbers, and what the arrows on it mean */
function ShotCard({ shot: x, forces }: { shot: SimShot; forces: boolean }) {
  const size = (i: 1 | 2) => Math.hypot(...x.now[i]);
  const rows: [string, string][] = [
    [t("Speed at the exit"), `${number(x.speed, 1)} m/s`], [t("Angle"), `${number(x.angle, 0)}°`], [t("Wheel"), `${number(x.rpm, 0)} rpm`], [t("Spin of the piece"), `${number(x.spin * 60, 0)} rpm`],
    [t("Distance"), `${number(x.distance, 1)} m`], [t("Time in the air"), `${number(x.time, 2)} s`], [t("Highest point"), `${number(x.peak, 1)} m`], ...(x.miss !== null ? [[t("From the middle"), `${number(x.miss * 100, 0)} cm`] as [string, string]] : []),
  ];
  const colour = (i: number) => `#${FORCES[i]!.toString(16).padStart(6, "0")}`;
  return (
    <div className="hud shot" aria-label={t("Numbers of the shot")}>
      <b className={x.hit === null ? "" : x.hit ? "ok" : "err"}>{x.hit === null ? t("In the air") : x.hit ? t("Hit") : t("Missed")}</b>
      <dl>{rows.map(([name, v]) => <div key={name}><dt>{name}</dt><dd className="num">{v}</dd></div>)}</dl>
      {forces && x.hit === null && <dl className="forces">{([[t("Speed"), `${number(Math.hypot(...x.now[0]), 1)} m/s`], [t("Air drag"), `${number(size(1), 1)} m/s²`], [t("Lift of the spin"), `${number(size(2), 1)} m/s²`], [t("Weight"), "9.8 m/s²"]] as const).map(([name, v], i) => <div key={name}><dt><i style={{ background: colour(i) }} />{name}</dt><dd className="num">{v}</dd></div>)}</dl>}
    </div>
  );
}

function Timeline({ at, onSeek, playing, onPlay }: { at: number; onSeek: (t: number) => void; playing: boolean; onPlay: () => void }) {
  const [span, setSpan] = useState<[number, number]>([0, at]);
  useEffect(() => void call("sim_series", { points: 2 }).then((r) => setSpan(r.span), () => {}), []);
  return (
    <span className="timeline">
      <button className="icon" aria-label={playing ? t("Stop the recording") : t("Play the recording")} title={t("Play the recording")} onClick={onPlay}><Icon name={playing ? "stop" : "play"} /></button>
      <input type="range" aria-label={t("Time of the recording")} min={span[0]} max={span[1]} step={0.02} value={at} onChange={(e) => onSeek(+e.target.value)} />
      <span className="num small">{number(at, 1)} s</span>
    </span>
  );
}

/** Drive pads for a finger or the mouse */
function Touch({ hands }: { hands: React.RefObject<Hands | null> }) {
  const Stick = ({ label, axes }: { label: string; axes: [number, number | null] }) => {
    const [at, setAt] = useState<[number, number]>([0, 0]);
    const put = (x: number, y: number) => {
      setAt([x, y]);
      const t = hands.current!.touch.axes;
      t[axes[0]] = x;
      if (axes[1] !== null) t[axes[1]] = -y;
    };
    const move = (e: React.PointerEvent) => {
      const r = e.currentTarget.getBoundingClientRect();
      const [x, y] = [((e.clientX - r.left) / r.width) * 2 - 1, axes[1] === null ? 0 : ((e.clientY - r.top) / r.height) * 2 - 1];
      const long = Math.max(1, Math.hypot(x, y));
      put(x / long, y / long);
    };
    return (
      <div className="stick" role="application" aria-label={label} onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), move(e))} onPointerMove={(e) => e.buttons && move(e)} onPointerUp={() => put(0, 0)} onLostPointerCapture={() => put(0, 0)} onPointerCancel={() => put(0, 0)}>
        <i style={{ transform: `translate(${at[0] * 34}px, ${at[1] * 34}px)` }} />
      </div>
    );
  };
  const button = (a: Action, name: string) => {
    const off = () => hands.current!.touch.actions.delete(a);
    // With the capture the release comes here, also when the pointer is over something else
    return <button key={a} className="soft" onPointerDown={(e) => (e.currentTarget.setPointerCapture(e.pointerId), hands.current!.touch.actions.add(a))} onPointerUp={off} onLostPointerCapture={off} onPointerCancel={off}>{name}</button>;
  };
  return (
    <div className="touch">
      <Stick label={t("Drive")} axes={[0, 1]} />
      <div className="keys">{button("intake", t("Take pieces"))}{button("aim", t("Aim at the goal"))}{button("shoot", t("Shoot"))}{button("feed", t("Human player"))}{button("up", t("Climber out"))}{button("down", t("Climber in"))}</div>
      <Stick label={t("Turn")} axes={[2, null]} />
    </div>
  );
}

// ---- panels ----------------------------------------------------------------------------------------------------------------

function Match({ options: o, change, fields, field, state }: { options: Options; change: (o: Partial<Options>) => void; fields: FieldInfo[]; field?: SimField; state: SimState | null }) {
  const info = fields.find((f) => f.id === field?.id);
  return (
    <>
      <h3>{t("Match")}</h3>
      <Row name={t("Field")}><Pick label={t("Field")} value={o.field ?? field?.id ?? ""} onChange={(id) => change({ field: id, start: 0 })} options={fields.map((f) => [f.id, f.season ? `${f.season} ${f.name}` : t(f.name)] as const)} /></Row>
      <Row name={t("Alliance")}><Pick label={t("Alliance")} value={o.alliance} onChange={(alliance) => change({ alliance })} options={[["blue", t("Blue")], ["red", t("Red")]]} /></Row>
      <Row name={t("Start place")}><Pick label={t("Start place")} value={String(o.start)} onChange={(v) => change({ start: +v })} options={(info?.starts ?? []).map((p, i) => [String(i), t(p.name)] as const)} /></Row>
      {info?.timed && <Row name={t("Time")}><Pick label={t("Time")} value={o.timed ? "match" : "free"} onChange={(v) => change({ timed: v === "match" })} options={[["free", t("Free practice")], ["match", t("Match with clock")]]} /></Row>}
      <Row name={t("Other robot")}><Pick label={t("Other robot")} value={o.opponent} onChange={(opponent) => change({ opponent })} options={[["none", t("none")], ["still", t("Stands in the way")], ["push", t("Pushes")]]} /></Row>
      {field && (
        <>
          {field.phases.length > 0 && <><h4>{t("Phases")}</h4><ul className="phases">{field.phases.map((p) => <li key={p.name} aria-current={state?.phase?.name === p.name || undefined}><span>{t(p.name)}</span><span className="num">{p.seconds} s</span></li>)}</ul></>}
          <details>
            <summary>{t("Where the numbers of the field are from")}</summary>
            <p className="small muted">{t("The field is made of simple shapes with the official sizes. It is not the CAD model of FIRST.")}</p>
            <ul className="small sources">
              {field.sources.map((x) => <li key={x.url}><a href={x.url} target="_blank" rel="noreferrer">{x.title}</a></li>)}
              {field.solids.filter((x, i, all) => x.note && all.findIndex((y) => y.name === x.name) === i).map((x) => <li key={x.name}><b>{x.name}</b>: {x.note}</li>)}
            </ul>
          </details>
        </>
      )}
      <p className="small muted">{t("Not in the model: bending, heat, squeezing of the pieces, the weight of the pieces in the robot, and forces of moving mechanisms on the robot.")}</p>
    </>
  );
}

function Robot({ about, options, change, drive, mechanisms, field }: {
  about: SimAbout; options: Options; change: (o: Partial<Options>) => void; drive?: Mechanism; mechanisms: Mechanism[]; field?: SimField;
}) {
  const r = about.robot;
  const put = (m: Mechanism, sim: object) => putSim(m.id, sim);
  const own = (k: string) => drive?.sim?.[k];
  const mm = (v: number) => Math.round(v * 10000) / 10;
  const deg = (v: number) => Math.round((v * 18000) / Math.PI) / 100;
  const can = (ok: boolean | null, text: ReactNode) => <li className={ok === null ? "muted" : ok ? "yes" : "no"}><span>{ok === null ? "–" : ok ? "✓" : "✗"}</span>{text}</li>;
  const has = (role: SimRole) => r.mechanisms.some((m) => m.role === role);
  const field_ = (k: string, name: string, value: number, unit: string, min?: number, max?: number) => <Row name={name}><Num label={name} value={value} unit={unit} min={min} max={max} onChange={(v) => v !== null && put(drive!, { [k]: v })} /></Row>;
  const shown = (m: SimMechanism, v: number) => Math.round((m.arm > 0 ? (v * 180) / Math.PI : v * 1000) * 10) / 10;
  const real = (m: SimMechanism, v: number) => (m.arm > 0 ? (v * Math.PI) / 180 : v / 1000);
  const bump = field?.solids.find((x) => "profile" in x.shape && x.climb);
  return (
    <>
      {!about.drive && (
        <div className="callout">
          <p>{t("The drawing has no drivetrain. This is an example robot with ordinary numbers.")}</p>
          <button className="main" onClick={() => set({ dialog: "template" })}>{t("Add a chassis")}</button>
        </div>
      )}
      <h3>{t("What can this robot do?")}</h3>
      <ul className="can">
        {can(true, t("Drives {0} m/s", number(about.top_speed, 1)))}
        {can(!!r.steer, r.steer ? t("Drives sideways (swerve)") : t("Drives sideways: it is a tank drive"))}
        {can(r.center[2] > 0 && about.tip_limit_g[1] > 0.8, t("Tips at {0} g ahead and {1} g to the side", number(about.tip_limit_g[0], 2), number(about.tip_limit_g[1], 2)))}
        {about.passage !== null && can(r.height < about.passage, t("Goes below the trench ({0} mm, robot {1} mm)", mm(about.passage), mm(r.height)))}
        {bump && can(null, t("Try the bump: the frame is {0} mm above the floor", mm(r.clearance)))}
        {can(has("intake"), t("Takes pieces from the floor"))}
        {can(r.capacity > 0, r.capacity ? t("Holds {0} pieces", r.capacity) : t("Holds pieces"))}
        {about.has_goal && can(!!about.range, about.range ? t("Shoots from {0} to {1} m", number(about.range[0], 1), number(about.range[1], 1)) : t("Shoots into the hub"))}
        {about.has_climb && can(about.rungs.length > 0, about.rungs.length ? t("Reaches: {0}", about.rungs.map((x) => t(x)).join(", ")) : t("Reaches a rung"))}
      </ul>
      {about.lent.length > 0 && <p className="small">{t("Not in the drawing, lent by the example robot: {0}", about.lent.map(roleName).join(", "))}</p>}
      <Check value={options.borrow} onChange={(borrow) => change({ borrow })}>{t("Lend the mechanisms that are missing")}</Check>

      {mechanisms.filter((m) => m.type !== "drivetrain").length > 0 && <h3>{t("Mechanisms")}</h3>}
      {r.mechanisms.map((m) => {
        const mine = mechanisms.find((x) => x.id === m.id);
        if (!mine) return null;
        const p = positions(m, mine.sim?.positions);
        return (
          <div key={m.id} className="mech">
            <Row name={m.name}><Pick label={`${m.name}: ${t("Task")}`} value={mine.sim?.role ?? ""} onChange={(role) => put(mine, { role: role || undefined })} options={[["", t("by itself: {0}", roleName(m.role))], ...ROLES.map(([k, n]) => [k, t(n)] as const)]} /></Row>
            {m.role === "position" && (
              <Row name={t("Positions 1, 2, 3")}>{p.map((v, i) => <Num key={i} label={`${m.name}: ${t("Position {0}", i + 1)}`} value={shown(m, v)} unit={m.arm > 0 ? "°" : "mm"} onChange={(x) => x !== null && put(mine, { positions: p.map((o, k) => (k === i ? real(m, x) : o)) })} />)}</Row>
            )}
          </div>
        );
      })}
      {drive && (
        <>
          <h3>{t("Drivetrain")}</h3>
          <Check value={!own("tank")} onChange={(v) => put(drive, { tank: !v })}>Swerve</Check>
          <Check value={!!own("drawn_mass")} onChange={(v) => put(drive, { drawn_mass: v })}>{t("Mass and centre from the drawing ({0} kg)", number(about.drawn_mass_kg, 1))}</Check>
          {r.capacity > 0 && field_("capacity", t("Pieces in the robot"), r.capacity, "", 0, 200)}
          {r.intake && (
            <>
              <h3>{t("Intake")}</h3>
              <Row name={t("Side")}><Pick label={t("Side")} value={r.intake.side} onChange={(intake_side) => put(drive, { intake_side })} options={[["front", t("Front")], ["back", t("Back")], ["left", t("Left")], ["right", t("Right")]]} /></Row>
              {field_("intake_width_mm", t("Width"), mm(r.intake.width), "mm", 50, 2000)}
              {field_("intake_reach_mm", t("Outside the bumpers"), mm(r.intake.reach), "mm", 0, 500)}
              {field_("intake_rate", t("Pieces each second"), r.intake.rate, "", 0.1, 100)}
            </>
          )}
          {r.shooter && (
            <>
              <h3>{t("Shooter")}</h3>
              <Row name={`${t("Exit X, Y, Z")} (mm)`}>{r.shooter.exit.map((v, i) => <Num key={i} label={`${t("Exit")} ${"XYZ"[i]}`} value={mm(v)} unit="mm" onChange={(x) => x !== null && put(drive, { exit_mm: r.shooter!.exit.map((o, k) => (k === i ? x : mm(o))) })} />)}</Row>
              {!has("hood") && field_("shot_angle_deg", t("Angle above the floor"), deg(r.shooter.angle), "°", 0, 90)}
              {field_("shot_yaw_deg", t("Direction on the robot"), deg(r.shooter.yaw), "°", -180, 180)}
              {field_("shooter_wheel_mm", t("Wheel diameter"), mm(r.shooter.wheel_radius * 2), "mm", 10, 500)}
              <Row name={t("The piece goes")}><Pick label={t("The piece goes")} value={r.shooter.transfer > 0.75 ? "1" : "0.5"} onChange={(v) => put(drive, { transfer: +v })} options={[["0.5", t("between a wheel and a hood")], ["1", t("between two wheels")]]} /></Row>
              {field_("shot_rate", t("Shots each second"), r.shooter.rate, "", 0.1, 60)}
            </>
          )}
          {r.hook && (
            <>
              <h3>{t("Climber")}</h3>
              <Row name={`${t("Hook X, Z")} (mm)`}>{r.hook.at.map((v, i) => <Num key={i} label={`${t("Hook")} ${"XZ"[i]}`} value={mm(v)} unit="mm" onChange={(x) => x !== null && put(drive, { hook_mm: r.hook!.at.map((o, k) => (k === i ? x : mm(o))) })} />)}</Row>
            </>
          )}
        </>
      )}
    </>
  );
}

function Keys({ controls, onChange, hands, options, change }: { controls: Controls; onChange: (c: Controls) => void; hands: React.RefObject<Hands | null>; options: Options; change: (o: Partial<Options>) => void }) {
  const [waiting, setWaiting] = useState<Action | null>(null);
  const [pad, setPad] = useState<string | null>(null);
  useEffect(() => {
    const timer = setInterval(() => setPad(hands.current?.gamepad ?? null), 400);
    return () => (clearInterval(timer), void (hands.current && (hands.current.listen = null)));
  }, []);
  const listen = (a: Action) => {
    setWaiting(a);
    hands.current!.listen = (b) => {
      hands.current!.listen = null;
      setWaiting(null);
      if (Object.keys(b).length) onChange({ ...controls, bindings: { ...controls.bindings, [a]: { ...controls.bindings[a], ...b } } });
    };
  };
  return (
    <>
      <h3>{t("Controls")}</h3>
      <p className="small muted">{pad ? t("Gamepad: {0}", isSony(pad) ? "PlayStation" : "Xbox") : t("No gamepad. Connect one and press a button of it.")}</p>
      <Check value={controls.relative} onChange={(relative) => onChange({ ...controls, relative })}>{t("Directions of the field")}</Check>
      <Row name={t("Dead zone of the sticks")}><Num label={t("Dead zone of the sticks")} value={controls.dead * 100} unit="%" min={0} max={60} onChange={(v) => v !== null && onChange({ ...controls, dead: v / 100 })} /></Row>
      <Row name={t("Slow speed")}><Num label={t("Slow speed")} value={controls.slow * 100} unit="%" min={5} max={100} onChange={(v) => v !== null && onChange({ ...controls, slow: v / 100 })} /></Row>
      <Check value={options.collects} onChange={(collects) => change({ collects })}>{t("Automatic intake")}</Check>
      <Row name={t("Loudness")}><input type="range" aria-label={t("Loudness")} min={0} max={1} step={0.05} value={options.sound ? options.volume : 0} onChange={(e) => change({ volume: +e.target.value, sound: +e.target.value > 0 })} /></Row>
      <Check value={options.touch} onChange={(touch) => change({ touch })}>{t("Controls on the screen")}</Check>
      <table className="keys">
        <thead><tr><th>{t("Action")}</th><th>{t("Key")}</th><th>{t("Gamepad")}</th></tr></thead>
        <tbody>
          <tr><td>{t("Drive")}</td><td>↑ ↓</td><td>{t("Left stick")}</td></tr>
          <tr><td>{t("Turn")}</td><td>← →</td><td>{t("Right stick")}</td></tr>
          {ACTIONS.map(([a, name]) => (
            <tr key={a}>
              <td>{t(name)}</td>
              <td colSpan={waiting === a ? 2 : 1}>{waiting === a ? <i className="busyText">{t("Press a key or a button")}</i> : <button className="key" title={t("Change")} aria-label={`${t(name)}: ${t("Change")}`} onClick={(e) => (e.currentTarget.blur(), listen(a))}>{keyName(controls.bindings[a].key)}</button>}</td>
              {waiting !== a && <td>{padName(controls.bindings[a].pad, pad ?? "")}</td>}
            </tr>
          ))}
        </tbody>
      </table>
      <button className="soft" onClick={() => onChange({ ...controls, bindings: standard() })}>{t("Use the first settings again")}</button>
    </>
  );
}

function Auto({ auto, setAuto, options, change, way, tank }: { auto: SimPoint[]; setAuto: ChangePoints; options: Options; change: (o: Partial<Options>) => void; way: number; tank: boolean }) {
  const edit = (i: number, p: Partial<SimPoint>) => setAuto((all) => all.map((x, k) => (k === i ? { ...x, ...p } : x)));
  return (
    <>
      <h3>{t("Autonomous")}</h3>
      <p className="small muted">{t("Click on the field to add a point. The view from above is best for this. In a match the robot drives through the points in the first period.")}</p>
      {options.camera !== "top" && <button className="soft" onClick={() => change({ camera: "top" })}>{t("From above")}</button>}
      <Check value={options.follow} onChange={(follow) => change({ follow })}>{t("Also in free practice")}</Check>
      {auto.length > 0 && <div className="point head small muted"><span /><span>X (m)</span><span>Y (m)</span>{!tank && <span>{t("Direction")} (°)</span>}</div>}
      {auto.map((p, i) => (
        <div key={i} className="point" aria-current={way === i || undefined}>
          <b>{i + 1}</b>
          <Num label={`X ${i + 1}`} value={p.x} unit="m" onChange={(x) => x !== null && edit(i, { x })} />
          <Num label={`Y ${i + 1}`} value={p.y} unit="m" onChange={(y) => y !== null && edit(i, { y })} />
          {!tank && <Num label={`${t("Direction")} ${i + 1}`} value={p.yaw} unit="°" empty onChange={(yaw) => edit(i, { yaw })} />}
          <Pick label={`${t("Action")} ${i + 1}`} value={p.act} onChange={(act) => edit(i, { act })} options={[["none", t("drive through")], ["stop", t("stop")], ["intake", t("take pieces on the way")], ["shoot", t("stop and shoot all")]]} />
          <button className="icon" aria-label={`${t("Delete")} ${i + 1}`} onClick={() => setAuto((all) => all.filter((_, k) => k !== i))}><Icon name="x" /></button>
        </div>
      ))}
      {auto.length > 0 && <button className="soft danger" onClick={() => setAuto(() => [])}>{t("Delete all points")}</button>}
    </>
  );
}

function Program({ start, onRun }: { start: SimStart; onRun: () => void }) {
  const [link, setLink] = useState<SimLink | null>(null);
  const [address, setAddress] = useState("127.0.0.1:3300");
  useEffect(() => {
    let live = true;
    const read = () => call<SimLink>("sim_link").then((x) => live && setLink(x), () => {});
    read();
    const timer = setInterval(read, 500);
    return () => (clearInterval(timer), void (live = false));
  }, [start]);
  const on = link?.status === "connected";
  const devices = link?.devices ?? {};
  const outs = Object.entries(devices).flatMap(([d, v]) => Object.keys(v).filter((k) => /^<|^<>/.test(k) && typeof v[k] === "number" && !/period|channel/.test(k)).map((k) => `${d} ${k}`));
  const ins = Object.entries(devices).flatMap(([d, v]) => (d.startsWith("Encoder/") ? [`${d} >count`] : Object.keys(v).filter((k) => /^<?>/.test(k) && typeof v[k] === "number").map((k) => `${d} ${k}`)));
  const name = (x: string) => x.replace(/ [<>]+/, " ");
  // Names of devices and values can have spaces
  const cut = (x: string) => (/^(.*?) ([<>].*)$/.exec(x)?.slice(1) ?? ["", ""]) as [string, string];
  const put = (edit: (m: SimLink["map"]) => void) => {
    const map = structuredClone(link!.map);
    edit(map);
    attempt(async () => setLink(await call("sim_link", { map })));
  };
  const line = (label: string, pair: { motor: any; sensor: any }, get: (m: SimLink["map"]) => { motor: any; sensor: any }) => (
    <tr key={label}>
      <td>{label}</td>
      <td>
        <Pick label={`${label}: ${t("Motor")}`} value={pair.motor ? `${pair.motor.device} ${pair.motor.key}` : ""} onChange={(v) => put((m) => { const [device, key] = cut(v); get(m).motor = v ? { device, key, invert: !!pair.motor?.invert } : null; })} options={[["", "–"], ...outs.map((o) => [o, name(o)] as const)]} />
        {pair.motor && <button className="key" aria-pressed={pair.motor.invert} title={t("Turn the direction around")} aria-label={`${label}: ${t("Turn the direction around")}`} onClick={() => put((m) => void (get(m).motor.invert = !pair.motor.invert))}>±</button>}
      </td>
      <td>
        <Pick label={`${label}: ${t("Sensor")}`} value={pair.sensor ? `${pair.sensor.device} ${pair.sensor.key}` : ""} onChange={(v) => put((m) => { const [device, key] = cut(v); get(m).sensor = v ? { ...pair.sensor, device, key, per_turn: pair.sensor?.per_turn ?? (key === ">count" ? 4096 : 1), invert: !!pair.sensor?.invert } : null; })} options={[["", "–"], ...ins.map((o) => [o, name(o)] as const)]} />
        {pair.sensor && <><button className="key" aria-pressed={pair.sensor.invert} title={t("Turn the direction around")} aria-label={`${label}: ${t("Sensor")} ±`} onClick={() => put((m) => void (get(m).sensor.invert = !pair.sensor.invert))}>±</button><Num label={`${label}: ${t("for one turn")}`} value={pair.sensor.per_turn} onChange={(v) => v && put((m) => void (get(m).sensor.per_turn = v))} /></>}
      </td>
    </tr>
  );
  const WHEELS = [t("Front left"), t("Front right"), t("Back left"), t("Back right")];
  return (
    <>
      <h3>{t("Robot program")}</h3>
      <p className="small muted">{t("Your own WPILib program can drive this robot. Start its simulation with the extension “WebSockets Server” and connect here. Motors, encoders, gyro, battery and the gamepad go between the two.")}</p>
      <pre className="code">{"wpi.sim.addWebsocketsServer().defaultEnabled = true"}</pre>
      <p className="small muted">{t("This line belongs in build.gradle of the robot program.")}</p>
      <div className="line">
        <Text label={t("Address")} value={address} onChange={setAddress} />
        {on || link?.status === "connecting" ? <button className="soft" onClick={() => attempt(async () => setLink(await call("sim_disconnect")))}>{t("Disconnect")}</button> : <button className="main" onClick={() => attempt(async () => (setLink(await call("sim_connect", { address })), onRun()))}>{t("Connect")}</button>}
      </div>
      <p role="status" className={on ? "ok" : link?.error ? "err" : "muted"}>{on ? t("Connected. {0} messages came, {1} went.", link!.received, link!.sent) : link?.status === "connecting" ? t("Connecting…") : link?.error ? t(link.error) : t("Not connected")}</p>
      {link && Object.keys(devices).length > 0 && (
        <>
          <h4>{t("Which device is which part")}</h4>
          <p className="small muted">{t("The first guess follows the order of the WPILib examples. The number at a sensor is its value for one turn of the output, or for one metre of a slider.")}</p>
          <table className="map">
            <thead><tr><th /><th>{t("Motor")}</th><th>{t("Sensor")}</th></tr></thead>
            <tbody>
              {WHEELS.map((w, i) => line(`${w}, ${t("drive")}`, link.map.drive[i]!, (m) => m.drive[i]!))}
              {start.robot.steer !== null && WHEELS.map((w, i) => line(`${w}, ${t("steering")}`, link.map.steer[i]!, (m) => m.steer[i]!))}
              {start.robot.mechanisms.map((x) => line(x.name, link.map.mechanisms[x.id] ?? { motor: null, sensor: null }, (m) => (m.mechanisms[x.id] ??= { motor: null, sensor: null })))}
              <tr><td>{t("Gyro")}</td><td /><td><Pick label={t("Gyro")} value={link.map.gyro ? `${link.map.gyro.device} ${link.map.gyro.key}` : ""} onChange={(v) => put((m) => { const [device, key] = cut(v); m.gyro = v ? { device, key, per_turn: 360, invert: false } : null; })} options={[["", "–"], ...ins.filter((x) => !x.startsWith("Encoder")).map((o) => [o, name(o)] as const)]} /></td></tr>
            </tbody>
          </table>
          {link.chosen && <button className="soft" onClick={() => attempt(async () => setLink(await call("sim_link", { map: "auto" })))}>{t("Guess again")}</button>}
        </>
      )}
    </>
  );
}

function Graphs({ running, at, onSeek }: { running: boolean; at: number; onSeek: (t: number) => void }) {
  const [data, setData] = useState<{ names: string[]; lines: (number | string)[][] } | null>(null);
  useEffect(() => {
    let live = true;
    const read = () => call("sim_series", { points: 300 }).then((r) => live && setData(r.series), () => {});
    read();
    const timer = running ? setInterval(read, 1000) : 0;
    return () => (clearInterval(timer), void (live = false));
  }, [running]);
  const save = (format: "csv" | "wpilog", name: string) =>
    attempt(async () => {
      const path = await chooseFile("save", t("Export"), [{ name, extensions: [format] }], `simulation.${format}`);
      if (path) say(t("Saved: {0}", (await call("sim_export", { path, format })).path));
    });
  const line = (name: string) => {
    const [time, values] = [data?.lines[0], data?.lines[data.names.indexOf(name)]];
    return time && values ? time.map((x, i) => [Number(x), Number(values[i])] as [number, number]) : [];
  };
  const parts = (data?.names ?? []).filter((n) => n.endsWith(" current (A)") && !/^(Battery|Drive) /.test(n)).map((n) => n.slice(0, -12));
  const chart = (title: string, names: [string, string][]) => <Chart key={title} title={title} x="s" lines={names.map(([n]) => line(n))} names={names.length > 1 ? names.map(([, n]) => n) : undefined} at={running ? undefined : at} onPick={onSeek} />;
  return (
    <>
      <h3>{t("Graphs")}</h3>
      <div className="line">
        <button className="soft" onClick={() => save("csv", "CSV")}>{t("Save as CSV")}</button>
        <button className="soft" onClick={() => save("wpilog", "WPILOG")}>{t("Save for AdvantageScope")}</button>
      </div>
      <p className="small muted">{t("Click in a graph to see that moment again. The recording keeps the last six minutes.")}</p>
      {chart(`${t("Battery voltage")} (V)`, [["Battery voltage (V)", ""]])}
      {chart(`${t("Current")} (A)`, [["Battery current (A)", t("battery")], ["Drive current (A)", t("drive")]])}
      {chart(`${t("Speed")} (m/s)`, [["Speed (m/s)", ""]])}
      {chart(`${t("Acceleration")} (g)`, [["Acceleration (g)", ""]])}
      {parts.map((p) => chart(`${p}, ${t("position or speed")}`, [[`${p} position`, ""]]))}
      {parts.map((p) => chart(`${p} (A)`, [[`${p} current (A)`, ""]]))}
    </>
  );
}
