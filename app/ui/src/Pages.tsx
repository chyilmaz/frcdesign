/** Pages of the settings, and messages that stay above an open window */
import { type ReactNode, useEffect, useRef, useState } from "react";
import { BackupSettings } from "./Backup";
import { t } from "./i18n";
import { set, useStore } from "./store";
import { TeamSettings } from "./Team";

const PAGES = { general: "General", team: "Team", backup: "Backup" } as const;
type Page = keyof typeof PAGES;
let first: Page = "general";

/** Opens the settings at one page */
export function settingsPage(page: Page) {
  first = page;
  set({ dialog: "settings" });
}

export function Pages({ children }: { children: ReactNode }) {
  const [page, setPage] = useState(first);
  useEffect(() => void (first = "general"), []);
  return (
    <>
      <div className="tabs">{(Object.keys(PAGES) as Page[]).map((p) => <button key={p} aria-current={p === page || undefined} onClick={() => setPage(p)}>{t(PAGES[p])}</button>)}</div>
      {page === "team" ? <TeamSettings /> : page === "backup" ? <BackupSettings /> : children}
    </>
  );
}

export function Toast() {
  const message = useStore((x) => x.message);
  const ref = useRef<HTMLDivElement>(null);
  // A window for questions covers everything that was there before it, so the message comes after it
  useEffect(() => void (message && ref.current?.showPopover()), [message]);
  return message && <div key={message.text} ref={ref} popover="manual" role="status" className={`toast ${message.kind}`} onClick={() => set({ message: null })}>{message.text}</div>;
}
