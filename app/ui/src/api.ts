import { invoke, isTauri } from "@tauri-apps/api/core";

/** In the application the requests go through Tauri; in a browser they go to the development server */
export const inApp = isTauri();
const token = new URLSearchParams(location.search).get("token") ?? "";

async function send(name: string, args: unknown): Promise<ArrayBuffer> {
  if (inApp) return invoke<ArrayBuffer>("request", { name, args });
  const answer = await fetch(`/api/${name}`, { method: "POST", headers: { "x-token": token }, body: JSON.stringify(args) });
  if (!answer.ok) throw await answer.text();
  return answer.arrayBuffer();
}

/** Errors are texts for the person */
export async function call<T = any>(name: string, args: unknown = {}): Promise<T> {
  return JSON.parse(new TextDecoder().decode(await send(name, args)));
}

export const raw = (name: string, args: unknown = {}) => send(name, args);

type Filter = { name: string; extensions: string[] };

/** A path that the person chooses, or null */
export async function chooseFile(kind: "open" | "save", title: string, filters: Filter[], name?: string): Promise<string | null> {
  if (inApp) return invoke<string | null>("choose_file", { kind, title, filters, name });
  return window.prompt(title, name ? `/tmp/${name}` : "");
}
