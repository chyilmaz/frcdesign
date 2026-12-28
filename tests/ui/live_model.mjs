/** Real tasks with a real model: live_model.mjs <model name> [address]. The result depends on the model, so this is a
 * measurement and not a part of the automatic tests. */
import { server } from "./server.mjs";
import { small } from "./robots.mjs";

const [model = "qwen3:8b", base_url = "http://127.0.0.1:11434/v1"] = process.argv.slice(2);
const s = await server();
const { settings } = await s.call("settings");
settings.providers = settings.providers.map((p) => (p.id === "ollama" ? { ...p, enabled: true, model, base_url } : p));
await s.call("set_settings", { settings });
const doc = async () => (await s.call("state")).document;

const TASKS = [
  ["plate", "Create an aluminium 6061 plate 200 mm x 100 mm x 6 mm with a 25 mm grid of 5 mm holes. Name it Sensor plate.", async () => {
    const p = (await doc()).parts.find((x) => /sensor plate/i.test(x.name));
    return !!p && p.features.some((f) => f.type === "hole");
  }],
  ["chassis", "Add a swerve chassis 700 mm long and 650 mm wide with SDS MK4i modules.", async () => (await doc()).assemblies.some((a) => a.instances.filter((i) => i.source.key === "sds-mk4i").length === 4)],
  ["question", "Is the robot below the weight limit of the season? Give the mass and the limit in kg.", async (t) => /52[.,]?/.test(t.answer) || /115/.test(t.answer)],
  ["simulation", "How long does the drivetrain need for 5 m, and what is its top speed? Use the simulation.", async (t) => /\d/.test(t.answer) && (t.events ?? []).some((e) => e.name === "simulate_mechanism" && !e.failed)],
  ["length", "Change the arm so that its tube is 600 mm long.", async () => JSON.stringify((await doc()).parts.find((p) => /arm tube/i.test(p.name))).includes("600")],
];
const results = [];
for (const [name, text, check] of TASKS) {
  if (name === "plate" || name === "chassis") await s.call("new", { name, season: 2026 });
  else await small(s.call);
  const start = Date.now();
  await s.call("ask", { text, specialist: "", selection: [] });
  let a;
  do {
    await new Promise((r) => setTimeout(r, 400));
    a = await s.call("assistant");
  } while (a.busy);
  const turn = a.talk.at(-1);
  const problems = a.proposal?.problems ?? [];
  let accepted = null;
  if (a.proposal) accepted = await s.call("accept").then(() => true, (e) => String(e));
  const ok = !turn.error && (await check(turn));
  results.push({ name, ok, seconds: +((Date.now() - start) / 1000).toFixed(1), tokens: turn.tokens, tools: (turn.events ?? []).filter((e) => e.event === "tool").map((e) => `${e.failed ? "!" : ""}${e.name}`), changes: turn.changes, problems, accepted, answer: turn.answer?.slice(0, 500), error: turn.error });
  console.log(JSON.stringify(results.at(-1), null, 1));
}
console.log(`${results.filter((r) => r.ok).length} of ${results.length} tasks done`);
s.stop();
process.exit(0);
