/** Newer versions of the application: found on the page of the releases, checked and put in place by the program */
import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { inApp } from "./api";
import { save } from "./commands";
import { t } from "./i18n";
import { attempt, s, say, set, useStore } from "./store";

/** The newer version, or null. Without the internet it is an error. */
export async function lookForUpdate(): Promise<string | null> {
  if (!inApp) return null;
  const found = await invoke<{ version: string } | null>("find_update");
  set({ update: found?.version ?? null });
  return found?.version ?? null;
}

/** Only there when a newer version exists */
export function UpdateButton() {
  const version = useStore((x) => x.update);
  const [busy, setBusy] = useState(false);
  if (!version) return null;
  const install = async () => {
    if (s.state!.dirty) await save();
    if (s.state!.dirty) return say(t("Save the project first"));
    setBusy(true);
    await attempt(() => invoke("install_update"));
    setBusy(false);
  };
  return <button className="ok" disabled={busy} title={t("Loads the new version and starts the application again")} onClick={install}>{busy ? t("Loading version {0}…", version) : t("Update to version {0}", version)}</button>;
}
