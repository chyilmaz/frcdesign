/** Messages that stay above an open window */
import { useEffect, useRef } from "react";
import { set, useStore } from "./store";

export function Toast() {
  const message = useStore((x) => x.message);
  const ref = useRef<HTMLDivElement>(null);
  // A window for questions covers everything that was there before it, so the message comes after it
  useEffect(() => void (message && ref.current?.showPopover()), [message]);
  return message && <div key={message.text} ref={ref} popover="manual" role="status" className={`toast ${message.kind}`} onClick={() => set({ message: null })}>{message.text}</div>;
}
