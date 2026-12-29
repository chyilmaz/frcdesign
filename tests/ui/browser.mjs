/** A small driver for Chrome over its debugging protocol; it needs only Node */
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const CHROME = process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
export const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** A new directory that goes away with this program. */
export function temporary(name) {
  const dir = mkdtempSync(join(tmpdir(), name));
  process.on("exit", () => {
    try {
      rmSync(dir, { recursive: true, force: true, maxRetries: 5 });
    } catch {
      // Chrome can still write its last file
    }
  });
  return dir;
}

export async function browser(url, { width = 1500, height = 940, language = "en", dark = false, motion = false, flags = [], scale = Number(process.env.SCALE ?? 2), table = true } = {}) {
  const profile = temporary("frc-chrome-");
  const chrome = spawn(CHROME, [
    "--headless=new", "--mute-audio", "--no-first-run", "--no-default-browser-check", "--disable-background-networking", "--disable-component-update", "--disable-sync", "--remote-debugging-port=0", `--user-data-dir=${profile}`,
    `--window-size=${width},${height}`, ...(process.platform === "darwin" ? ["--use-angle=metal"] : []), "--enable-gpu", `--lang=${language}`, ...flags, "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  const address = await new Promise((done, fail) => {
    let text = "";
    chrome.stderr.on("data", (d) => {
      text += d;
      const m = text.match(/ws:\/\/[^\s]+/);
      if (m) done(m[0]);
    });
    chrome.on("exit", () => fail(new Error(`Chrome did not start: ${text}`)));
  });
  const base = `http://${new URL(address).host}`;
  const page = (await (await fetch(`${base}/json`)).json()).find((t) => t.type === "page");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (socket.onopen = r));
  let id = 0;
  const open = new Map();
  const problems = [];
  let answer = null;
  socket.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) {
      const [done, fail] = open.get(m.id);
      open.delete(m.id);
      m.error ? fail(new Error(m.error.message)) : done(m.result);
    } else if (m.method === "Runtime.exceptionThrown") problems.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    else if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") problems.push(m.params.args.map((a) => a.value ?? a.description).join(" "));
    else if (m.method === "Page.javascriptDialogOpening") send("Page.handleJavaScriptDialog", { accept: answer !== null, promptText: String(answer ?? "") });
  };
  const send = (method, params = {}) => new Promise((done, fail) => {
    open.set(++id, [done, fail]);
    socket.send(JSON.stringify({ id, method, params }));
  });
  await send("Runtime.enable");
  await send("Page.enable");
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: false });
  await send("Emulation.setLocaleOverride", { locale: language }).catch(() => {});
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: dark ? "dark" : "light" }, { name: "prefers-reduced-motion", value: motion ? "no-preference" : "reduce" }] });
  // The tests look at the tables below the picture
  if (table) await send("Page.addScriptToEvaluateOnNewDocument", { source: `try { localStorage.getItem("columns") ?? localStorage.setItem("columns", JSON.stringify({ panel: true })); } catch {}` });
  await send("Page.navigate", { url });

  const js = async (expression) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(`${expression.slice(0, 200)}: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`);
    return r.result.value;
  };
  const until = async (expression, limit = 15000) => {
    const end = Date.now() + limit;
    for (;;) {
      const v = await js(`(async () => { const v = await (${expression}); return v instanceof Node ? true : v; })()`).catch(() => null);
      if (v) return v;
      if (Date.now() > end) throw new Error(`not in ${limit} ms: ${expression}`);
      await wait(40);
    }
  };
  const mouse = (type, x, y, more = {}) => send("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mouseReleased" ? 0 : more.button === "right" ? 2 : 1, clickCount: 1, ...more });
  const click = async (x, y, more) => {
    await mouse("mouseMoved", x, y, { buttons: 0, button: "none" });
    await mouse("mousePressed", x, y, more);
    await mouse("mouseReleased", x, y, more);
  };
  /** Middle of the visible element with this text or selector */
  const look = (what, within) => until(`(() => {
    const roots = [...document.querySelectorAll(${JSON.stringify(within)})];
    const all = roots.flatMap((r) => ${what.startsWith("css:")} ? [...r.querySelectorAll(${JSON.stringify(what.slice(4))})]
      : [...r.querySelectorAll("button, a, label, summary, td, option")].filter((e) => (e.textContent.trim() === ${JSON.stringify(what)} || e.getAttribute("aria-label") === ${JSON.stringify(what)})));
    const e = all.find((e) => e.getClientRects().length && !e.disabled);
    if (!e) return null;
    e.scrollIntoView({ block: "nearest" });
    window.found = e;
    const b = e.getBoundingClientRect();
    return [b.x + b.width / 2, b.y + b.height / 2];
  })()`).catch(() => { throw new Error(`"${what}" is not in ${within}`); });
  /** Waits until it stays at the same place */
  const find = async (what, within = "body") => {
    for (let last = await look(what, within); ; ) {
      await wait(60);
      const now = await look(what, within);
      if (Math.hypot(now[0] - last[0], now[1] - last[1]) < 0.5) return now;
      last = now;
    }
  };
  const press = async (what, within) => {
    // On a slow computer the window can move between the search and the click: such a click does nothing and is made again
    for (let i = 0; i < 5; i++) {
      const at = await find(what, within);
      await js(`(() => {
        const aim = window.found, kinds = ["pointerdown", "mousedown", "pointerup", "mouseup", "click"];
        window.hit = undefined;
        const see = (e) => { hit ??= aim.contains(e.target); if (!hit) e.stopImmediatePropagation(), e.preventDefault(); };
        window.unsee?.();
        kinds.forEach((k) => addEventListener(k, see, true));
        window.unsee = () => kinds.forEach((k) => removeEventListener(k, see, true));
      })()`);
      await click(...at);
      // Without an answer the click opened another page
      if ((await js(`(() => { window.unsee?.(); return window.hit; })()`).catch(() => true)) !== false) return;
    }
    await click(...(await find(what, within)));
  };
  /** A command in one of the menus of the bar: the first adds a part, the last has everything else */
  const inBar = (which) => async (what) => (await press(`css:.ribbon > button:${which}-of-type`, "body"), await press(what, ".popup"));
  return {
    add: inBar("first"), more: inBar("last"),
    /** A command in the menu of the project */
    menu: async (what) => (await press("css:button.title", ".top"), await until(`!!document.querySelector(".top .popup details")`), await js(`(document.querySelector(".top .popup details").open = true, 0)`), await press(what, ".popup")),
    js, until, send, problems, mouse, click, find,
    press,
    drag: async (from, to, steps = 12) => {
      await mouse("mouseMoved", ...from, { buttons: 0, button: "none" });
      await mouse("mousePressed", ...from);
      for (let i = 1; i <= steps; i++) {
        await mouse("mouseMoved", from[0] + ((to[0] - from[0]) * i) / steps, from[1] + ((to[1] - from[1]) * i) / steps);
        await wait(16);
      }
      await mouse("mouseReleased", ...to);
    },
    key: async (key, { code = key, modifiers = 0, hold = 0 } = {}) => {
      const k = { key, code, modifiers, windowsVirtualKeyCode: { Enter: 13, Escape: 27, Backspace: 8, ArrowDown: 40 }[key] ?? key.toUpperCase().charCodeAt(0) };
      await send("Input.dispatchKeyEvent", { type: "keyDown", ...k, ...(key.length === 1 && !modifiers && { text: key }), ...(key === "Enter" && { text: "\r" }) });
      if (hold) await wait(hold);
      await send("Input.dispatchKeyEvent", { type: "keyUp", ...k });
    },
    /** Replaces the text of a field and leaves it */
    fill: async (what, text, within) => {
      const at = await find(what, within);
      await click(...at);
      await js(`document.activeElement.select?.()`);
      await send("Input.insertText", { text });
      await js(`document.activeElement.blur()`);
    },
    choose: (what, value) => js(`(() => {
      const e = document.querySelector(${JSON.stringify(what)});
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(e, ${JSON.stringify(value)});
      e.dispatchEvent(new Event("change", { bubbles: true }));
      return e.value;
    })()`),
    /** Text for the next browser dialog; null cancels it */
    answer: (text) => (answer = text),
    shot: async (file) => writeFileSync(file, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64")),
    close: async () => {
      // Chrome can end before it answers
      await Promise.race([send("Browser.close").catch(() => {}), new Promise((r) => (socket.onclose = r)), wait(3000)]);
      chrome.kill();
    },
  };
}
