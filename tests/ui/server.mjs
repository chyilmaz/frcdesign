/** Starts the development server with an empty data directory */
import { spawn } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { temporary } from "./browser.mjs";

const root = resolve(import.meta.dirname, "../..");
const programs = process.env.FRC_PROGRAMS ?? join(root, ".build/core/target/release");

/** The tests use all tools and start without the start menu; `plain` is the window of a new installation */
export async function server(data = temporary("frc-data-"), env = {}, plain = false) {
  const settings = join(data, "settings.json");
  if (!plain && !existsSync(settings)) writeFileSync(settings, JSON.stringify({ full: true, start: "new" }));
  const child = spawn(join(programs, "frc-devserver"), ["0", join(programs, "frc-geometry"), data, join(root, ".build/app/ui")], {
    // Tests never use the key store of the person
    stdio: ["ignore", "pipe", "inherit"], env: { ...process.env, FRC_SECRETS: "memory", ...env },
  });
  const url = await new Promise((done, fail) => {
    child.stdout.on("data", (d) => done(String(d).trim()));
    child.on("exit", () => fail(new Error("the server stopped")));
  });
  const { origin, searchParams } = new URL(url);
  return {
    url, data, child,
    call: async (name, args = {}) => {
      const r = await fetch(`${origin}/api/${name}`, { method: "POST", headers: { "x-token": searchParams.get("token") }, body: JSON.stringify(args) });
      if (!r.ok) throw new Error(`${name}: ${await r.text()}`);
      return r.headers.get("content-type") === "application/json" ? r.json() : r.arrayBuffer();
    },
    stop: (signal) => child.kill(signal),
  };
}

/** The server of a team */
export async function teamServer({ data = temporary("frc-team-"), port = 0 } = {}) {
  const child = spawn(join(programs, "frc-server"), ["--data", data, "--bind", `127.0.0.1:${port}`], { stdio: ["ignore", "pipe", "ignore"] });
  const url = await new Promise((done, fail) => {
    child.stdout.on("data", (d) => done(String(d).trim()));
    child.on("exit", () => fail(new Error("the server of the team stopped")));
  });
  return { url, data, child, code: () => readFileSync(join(data, "setup-code.txt"), "utf8").trim(), stop: () => child.kill() };
}
