export type V3 = [number, number, number];
export type V2 = [number, number];
export type Transform = { at: V3; rotation: [number, number, number, number] };
export type Frame = { origin: V3; z: V3; x: V3 };

export type Feature = { id: string; name: string; enabled?: boolean; type: string; [field: string]: any };
export type Part = { id: string; name: string; material: string; color?: string; mass_kg?: number; features: Feature[]; /** Steps that “Make lighter” made */ pockets?: Record<string, object> };
export type Source = { type: "part"; id: string } | { type: "assembly"; id: string } | { type: "component"; key: string; length?: number };
export type Electrical = { can_id?: number; can_bus?: string; channel?: number; breaker_a?: number; wire_awg?: number };
export type Instance = {
  id: string; name: string; source: Source; transform: Transform; hidden?: boolean; color?: string; electrical?: Electrical;
};
export type Joint = {
  id: string; name: string; kind: "fixed" | "revolute" | "slider"; parent: string; child: string; origin: V3; axis: V3;
  limits?: V2; value: number; follows?: { joint: string; ratio: number };
};
export type Assembly = { id: string; name: string; instances: Instance[]; joints: Joint[] };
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

export type Shape = { origin: { part?: string; component?: string; missing?: string }; key: string | null; features: string[] };
export type Leaf = { path: string[]; name: string; shape: number; matrix: number[]; color: string; hidden: boolean };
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
  mode: "edges" | "plain" | "wires" | "clear";
};
/** A cut through the robot; without `at` it is in the middle */
export type Section = { axis: 0 | 1 | 2; at: number | null; flip: boolean };
export type TeamRule = { name: string; measure: string; least?: number | null; most?: number | null; must: boolean };
export type Settings = {
  language: string; theme: string; welcomed: boolean; inches: boolean; providers: Provider[]; local_only: boolean; task_steps: number;
  task_tokens: number; memory: string; recent: string[]; mcp: boolean; mcp_ask: boolean;
  look: Look; step_mm: number; step_degrees: number; zoom_to_pointer: boolean; turn_speed: number; ask_delete: boolean; keys: Record<string, string>;
  autosave_s: number; processes: number; rules: TeamRule[]; simple: boolean;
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
export type Pose = { at: V3; rotation: [number, number, number, number] };
export type DriveState = {
  t: number; robot: Pose; blocks: Pose[]; speed: number; loads: number[]; slipping: boolean[]; supply_a: number; battery_v: number; tipped: boolean;
  peak_g: number;
};
export type DriveStart = {
  setup: { field: V2; blocks: [V2, number, number][]; frame: V2; mass_kg: number }; state: DriveState; origin_mm: V3; tip_limit_g: V2;
};

/** One kind of difference to a project of the older application */
export type Imported = { what: string; count: number; names: string[] };
