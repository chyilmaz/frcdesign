export type V3 = [number, number, number];
export type V2 = [number, number];
export type Transform = { at: V3; rotation: [number, number, number, number] };
export type Frame = { origin: V3; z: V3; x: V3 };

export type Feature = { id: string; name: string; enabled?: boolean; type: string; [field: string]: any };
/** The numbers from which a part or an assembly was made */
export type Made = { id: string; name: string; values: Record<string, unknown> };
export type Part = { id: string; name: string; material: string; color?: string; mass_kg?: number; features: Feature[]; make?: Made; /** Steps that “Make lighter” made */ pockets?: Record<string, object> };
export type Source = { type: "part"; id: string } | { type: "assembly"; id: string } | { type: "component"; key: string; length?: number };
export type Electrical = { can_id?: number; can_bus?: string; channel?: number; breaker_a?: number; wire_awg?: number };
export type Instance = {
  id: string; name: string; source: Source; transform: Transform; hidden?: boolean; color?: string; electrical?: Electrical;
};
export type Joint = {
  id: string; name: string; kind: "fixed" | "revolute" | "slider"; parent: string; child: string; origin: V3; axis: V3;
  limits?: V2; value: number; follows?: { joint: string; ratio: number };
};
export type Assembly = { id: string; name: string; instances: Instance[]; joints: Joint[]; make?: Made };
export type Mechanism = {
  id: string; name: string; type: string; motor: string; motors: number; ratio: number; efficiency: number; current_limit_a: number;
  joint?: string; [field: string]: any;
};
export type WireEnd = { instance: string; port: string; path?: string[] };
export type WireKind = "power" | "positive" | "negative" | "phase" | "can" | "signal" | "network";
export type Wire = { id: string; name: string; kind?: WireKind; from: WireEnd; to: WireEnd; channel?: number; auto?: boolean; awg?: number; breaker_a?: number; length_mm?: number };
export type Note = { id: string; name: string; text: string; source: string };
export type Doc = {
  name: string; season?: number; root: string; parts: Part[]; assemblies: Assembly[]; mechanisms: Mechanism[]; wires: Wire[]; notes: Note[];
  /** Numbers of the team for the checks */
  extra: Record<string, unknown>;
};
export type State = {
  document: Doc; path: string | null; dirty: boolean; revision: number;
  /** Different for every project that was open in this run */
  project: number; undo: string[]; redo: string[];
};

export type Shape = { origin: { part?: string; component?: string; missing?: string }; key: string | null; features: string[]; glass?: boolean };
export type Leaf = { path: string[]; name: string; shape: number; matrix: number[]; color: string; hidden: boolean; bumper: boolean };
export type SceneData = {
  shapes: Shape[]; leaves: Leaf[];
  /** Place of each instance in its assembly, with the joints as shown */
  places: Record<string, Transform>;
};

export type Face = {
  surface: "plane" | "cylinder" | "other"; center: V3; normal: V3; axis: V3; x: V3; radius: number; hole: boolean; area: number; triangles: number;
  /** 0x1rrggbb, only from the file of a maker */
  color?: number;
};
export type Edge = { curve: string; start: V3; middle: V3; end: V3; radius?: number; points: number };
export type Solid = {
  volume: number; area: number; center: V3; low: V3; high: V3; bodies: number; faces: Face[]; edges: Edge[]; vertices: number;
  triangles: number; edge_points: number; ms: number;
};
export type Body = {
  solid?: Solid; error?: string; step?: number | null;
  positions: Float32Array; normals: Float32Array; indices: Uint32Array; edges: Float32Array;
  /** Meshes with fewer triangles and the same vertices */
  coarse: { indices: Uint32Array; error: number }[];
};

export type Component = {
  id: string; name: string; manufacturer: string; partNumber?: string; category: string; massKg?: number; envelopeMm?: V3; shape?: any;
  specs: Record<string, any>; sources: { url: string; what: string; retrieved?: string }[]; verified?: string;
  status: "verified" | "reference" | "partial" | "local"; cadUrl?: string; cad?: { sha256: string; fileName: string }; description_en: string; description_tr: string;
};
export type Finding = {
  code: string; level: "error" | "warning" | "unknown" | "pass"; rule: string | null; value: number | null; limit: number | null; unit: string;
  items: string[]; detail: string;
};
export type BomLine = {
  name: string; count: number; manufacturer: string; part_number: string; material: string; mass_kg: number | null; size_mm: V3 | null;
  made: boolean; url: string;
};
export type Overlaps = {
  pairs: { paths: [string[], string[]]; names: [string, string]; volume_mm3: number; envelope: boolean }[];
  compared: number; undecided: number; no_shape: number;
};
export type WireLength = { wire: string; length_mm: number; given: boolean; routed: boolean; estimated_end: boolean; moves: boolean; loss_v: number | null; copper_kg: number | null };
/** Of a clip: width and height. Of a ring: diameter and 0. */
type WireMark = { at: V3; along: V3; out: V3; size: [number, number]; wires: number };
/** Lines of the wires in the coordinates of the robot */
export type WirePlaces = { wires: { wire: string; points: V3[]; out: V3 }[]; clips: WireMark[]; grommets: WireMark[]; lost: string[]; ms: number; spots: number };
export type Proposal = {
  wires: Wire[]; new: number; removed: number; kept_by_hand: number; devices: number; missing: { role: string; count: number; key: string }[];
  notes: { code: string; items: string[]; detail: string }[]; command: object | null;
};
export type Device = WireEnd & { name: string; role: string; can: boolean; drive: string | null };
export type Analysis = {
  mass: { mass_kg: number; center: V3; unknown: string[]; mass_without_battery_kg: number; wires_kg: number };
  extent: { low: V3; high: V3; frame_perimeter: number; outside: number }; findings: Finding[]; bom: BomLine[]; wires: WireLength[]; check_ms: number; parts: number;
};
export type Season = { year: number; game: string; source?: string; manual?: string; drawings?: string; notes: string[]; final: boolean };
export type Provider = { id: string; name: string; kind: "anthropic" | "open_ai_compatible"; base_url: string; model: string; enabled: boolean; local: boolean };
export type Look = {
  accent: string; size: number; motion: string; quality: string; shadows: boolean; corners: boolean; grid: boolean; flat: boolean;
  mode: "edges" | "plain" | "wires" | "clear"; density: string; resolution: number; pictures_s: number; detail: string; background: string; axes: boolean;
  grid_mm: number; lines: number; angle: number; travel_ms: number;
};
/** How the mouse and the touchpad move the view */
export type Mouse = { buttons: string; pan_speed: number; zoom_speed: number; reverse: boolean; touchpad: boolean };
/** A cut through the robot; without `at` it is in the middle */
export type Section = { axis: 0 | 1 | 2; at: number | null; flip: boolean };
export type TeamRule = { name: string; measure: string; least?: number | null; most?: number | null; must: boolean };
export type Settings = {
  language: string; theme: string; welcomed: boolean; inches: boolean; providers: Provider[]; local_only: boolean; task_steps: number;
  task_tokens: number; memory: string; recent: string[]; mcp: boolean; mcp_ask: boolean;
  look: Look; step_mm: number; step_degrees: number; zoom_to_pointer: boolean; turn_speed: number; ask_delete: boolean; keys: Record<string, string>;
  autosave_s: number; processes: number; rules: TeamRule[]; full: boolean; person: string; team_number: number; mouse: Mouse; decimals: number; low_power: boolean; start: string;
  save_project: boolean; save_after_s: number; versions: number; memory_mb: number; check_auto: boolean; overlaps_auto: boolean; magnet: boolean;
  magnet_px: number; exports: { format: string; name: string; fine: boolean }; remember: boolean;
};
export type AiEvent = {
  event: "provider" | "fallback" | "text" | "tool"; name?: string; model?: string; reason?: string; who?: string; text?: string; input?: any;
  failed?: boolean; answer?: string;
};
export type Turn = {
  request: string; answer?: string; error?: string; tokens?: number; model?: string; changes?: string[]; events?: AiEvent[];
  decision?: "accepted" | "rejected";
};
export type Assistant = { busy: boolean; talk: Turn[]; events: AiEvent[]; proposal: { changes: string[]; problems: string[]; by: string | null } | null };
/** The connection for programs that speak MCP */
export type McpState = {
  on: boolean; error: string | null; clients: string[]; last: { at: number; who: string; tool: string; failed: boolean } | null; seq: number;
  project: number; revision: number; changes: { seq: number; at: number; who: string; text: string; kind: "change" | "proposal" | "file" }[];
};
/** Something that a client wants from the window */
export type McpJob = { id: number; kind: "picture" | "selection"; proposal?: boolean; from?: V3; item?: string | null; alone?: boolean; width?: number; height?: number };

/** A face or a point that the person picked */
export type Pick = { leaf: number; face: number; point: V3; /** Place of the camera */ eye: V3 };

/** One kind of difference to a project of the older application */
export type Imported = { what: string; count: number; names: string[] };

// ---- simulation, see crates/frc-engine/src/sim -------------------------------------------------------------------------

export type Alliance = "blue" | "red";
export type SimShape = { box: V3 } | { profile: [V2[], number] } | { hex: V2 } | { rung: V2 };
export type SimSolid = { name: string; shape: SimShape; at: V3; yaw: number; alliance: Alliance | null; color: string | null; look: string | null; climb: boolean; source: string; note: string | null };
export type SimField = {
  id: string; name: string; season: number | null; about: string; size: V2; rails: V3; solids: SimSolid[]; sources: { title: string; url: string }[];
  tapes: { name: string; at: V2; size: V2; alliance: Alliance | null }[]; piece: { name: string; radius: number; color: string; drag: number; mass_kg: number } | null;
  goals: { name: string; alliance: Alliance; at: V2; across: number; rim: number }[]; feeders: { name: string; alliance: Alliance; at: V3; yaw: number; width: number; holds: number; slope: number }[];
  climbs: { alliance: Alliance; at: V2; rungs: { name: string; z: number }[]; levels: { name: string }[] }[]; phases: { name: string; seconds: number }[]; zone: number | null; zone_rule: string | null;
  tags: { id: number; at: V3; yaw: number }[]; tag_size: number; starts: { name: string; at: V2; yaw: number }[];
};
export type SimRole = "intake" | "deploy" | "feeder" | "shooter" | "hood" | "turret" | "climber" | "position" | "spin";
export type SimMechanism = { id: string; name: string; role: SimRole; from: number; to: number; arm: number; speed: number };
export type SimRobot = {
  mass_kg: number; center: V3; frame: V2; height: number; clearance: number; bumper: number; bumper_z: V2; wheel_base: number; track_width: number; wheel_radius: number;
  steer: number | null; mechanisms: SimMechanism[]; capacity: number; intake: { side: "front" | "back" | "left" | "right"; width: number; reach: number; rate: number } | null;
  shooter: { exit: V3; yaw: number; angle: number; wheel_radius: number; transfer: number; rate: number } | null; hook: { at: V2; width: number } | null;
};
export type SimAbout = {
  robot: SimRobot; drive: string | null; bumpers: boolean; lent: SimRole[]; drawn_mass_kg: number; range: V2 | null; tip_limit_g: V2; top_speed: number; passage: number | null;
  rungs: string[]; has_goal: boolean; has_climb: boolean;
};
export type SimState = {
  t: number; rest: number; robots: { at: V3; rotation: [number, number, number, number]; wheels: V2[] }[]; speed: number; velocity: V2; spin: number;
  wheels: { speed: number; load: number; slips: boolean; amps: number }[]; battery_v: number; supply_a: number; drive_a: number; lowest_v: number; energy_wh: number; tilt: number;
  g: number; peak_g: number; mechanisms: { id: string; name: string; at: number; shown: number; speed: number; amps: number; supply: number }[]; held: number; chute: number[];
  score: V2; counts: { shots: number; scored: number; taken: number; wasted: number }; aim: { distance: number; possible: boolean; ready: boolean; speed: number; angle: number; time: number };
  level: number | null; hanging: boolean; phase: { name: string; left: number } | null; clock: number; enabled: boolean; auto: boolean; over: boolean; active: [boolean, boolean];
  first: Alliance | null; way: number; warnings: string[]; events?: { t: number; name: string; value: number }[]; linked?: boolean;
};
export type SimPoint = { x: number; y: number; yaw?: number | null; act: "none" | "stop" | "intake" | "shoot" };
export type SimStart = { field: SimField; robot: SimRobot; state: SimState; origin_mm: V3; range: V2 | null; bumpers: boolean; drawn: boolean; lent: SimRole[];
  /** The joint of the drawing that each mechanism moves, and if it only spins */
  joints: Record<string, [string, boolean]> };
export type SimOut = { device: string; key: string; invert: boolean };
export type SimIn = { device: string; key: string; per_turn: number; invert: boolean };
export type SimPair = { motor: SimOut | null; sensor: SimIn | null };
export type SimMap = { drive: SimPair[]; steer: SimPair[]; mechanisms: Record<string, SimPair>; gyro: SimIn | null };
export type SimLink = { status: "off" | "connecting" | "connected"; error: string | null; address: string | null; devices: Record<string, Record<string, unknown>>; received: number; sent: number; map: SimMap; chosen: boolean };
