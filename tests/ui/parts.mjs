// Reads a folder with files of makers and prints times: node tests/ui/parts.mjs <folder> <data directory>
import { readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { wait } from "./browser.mjs";
import { server } from "./server.mjs";

const [folder, data] = process.argv.slice(2);
const s = await server(data);
const start = performance.now();
let state = await s.call("connect_parts", { path: folder });
for (let last = 0; state.running; await wait(1000)) {
  state = await s.call("parts_state");
  if (performance.now() - last > 30000) console.log(((last = performance.now()) - start) / 1000 | 0, "s", state.done, "/", state.total, state.now.join(", "));
}
console.log(JSON.stringify({ seconds: (performance.now() - start) / 1000, done: state.done, failed: state.failed }, null, 1));
const size = (end) => readdirSync(join(data, "assets")).filter((f) => f.endsWith(end)).reduce((n, f) => n + statSync(join(data, "assets", f)).size, 0) / 1e6;
console.log("MB: step", size(".step"), "shape", size(".shape-l"), "body", size(".body"));
s.stop();
process.exit(0);
