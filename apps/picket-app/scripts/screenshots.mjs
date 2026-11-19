// Captures the user-guide screenshots from the app's demo mode (no daemon needed).
//
// Usage (from apps/picket-app):
//   pnpm dev                                   # in another terminal: Vite on :1420
//   node scripts/screenshots.mjs [chrome-path]
//
// Drives headless Chrome over the DevTools protocol with Node's built-in WebSocket, so
// it needs no extra packages. Writes PNGs to docs/screenshots/.
import { spawn } from "node:child_process";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const APP = process.env.PICKET_APP_URL ?? "http://localhost:1420";
const CHROME = process.argv[2] ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const OUT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../docs/screenshots");
const PORT = 9333;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function devtools() {
  for (let i = 0; i < 50; i++) {
    try {
      return await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json();
    } catch {
      await sleep(200);
    }
  }
  throw new Error("Chrome did not start its DevTools endpoint");
}

async function openPage() {
  const target = await (await fetch(`http://127.0.0.1:${PORT}/json/new?about:blank`, { method: "PUT" })).json();
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r, e) => {
    ws.onopen = r;
    ws.onerror = e;
  });
  let id = 0;
  const pending = new Map();
  const waiters = [];
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? reject(new Error(msg.error.message)) : resolve(msg.result);
    } else if (msg.method) {
      for (const w of waiters.splice(0)) w(msg);
    }
  };
  const send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      pending.set(++id, { resolve, reject });
      ws.send(JSON.stringify({ id, method, params }));
    });
  const nextEvent = (name) =>
    new Promise((resolve) => {
      const wait = (msg) => (msg.method === name ? resolve(msg) : waiters.push(wait));
      waiters.push(wait);
    });
  await send("Page.enable");
  return { send, nextEvent, close: () => ws.close() };
}

async function shot(page, { name, url, width, height, dark = false, before }) {
  await page.send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: false });
  await page.send("Emulation.setEmulatedMedia", {
    features: [
      { name: "prefers-color-scheme", value: dark ? "dark" : "light" },
      { name: "prefers-reduced-motion", value: "reduce" },
    ],
  });
  const loaded = page.nextEvent("Page.loadEventFired");
  await page.send("Page.navigate", { url });
  await loaded;
  await sleep(1200);
  if (before) {
    await page.send("Runtime.evaluate", { expression: `(async () => { ${before} })()`, awaitPromise: true });
    await sleep(700);
  }
  const { data } = await page.send("Page.captureScreenshot", { format: "png" });
  writeFileSync(path.join(OUT, `${name}.png`), Buffer.from(data, "base64"));
  console.log(`wrote docs/screenshots/${name}.png`);
}

const click = (selector) => `document.querySelector(${JSON.stringify(selector)})?.click();`;
const clickByText = (tag, text) =>
  `[...document.querySelectorAll(${JSON.stringify(tag)})].find((e) => e.textContent.trim().startsWith(${JSON.stringify(text)}))?.click();`;
const desktop = `document.documentElement.style.background = '#557392'; document.body.style.background = '#557392';`;

mkdirSync(OUT, { recursive: true });
const profile = mkdtempSync(path.join(tmpdir(), "picket-shots-"));
const chrome = spawn(
  CHROME,
  ["--headless=new", `--remote-debugging-port=${PORT}`, `--user-data-dir=${profile}`, "--hide-scrollbars", "--no-first-run"],
  { stdio: "ignore" },
);
try {
  await devtools();
  const page = await openPage();
  // Start from default settings in the demo's browser storage.
  await shot(page, { name: "_reset", url: APP, width: 380, height: 200, before: "localStorage.clear();" });
  rmSync(path.join(OUT, "_reset.png"));

  await shot(page, { name: "popover", url: APP, width: 380, height: 760 });
  await shot(page, { name: "popover-dark", url: APP, width: 380, height: 760, dark: true });
  await shot(page, {
    name: "appearance",
    url: APP,
    width: 380,
    height: 1560,
    before: `${click('button[aria-label="Appearance"]')} await new Promise((r) => setTimeout(r, 300)); ${click('input[name="style"][value="companion"]')}`,
  });
  await shot(page, {
    name: "companion-question",
    url: `${APP}/?view=companion`,
    width: 400,
    height: 470,
    before: desktop,
  });
  await shot(page, {
    name: "companion-permission",
    url: `${APP}/?view=companion`,
    width: 400,
    height: 470,
    before: `${desktop} ${clickByText("button", "Answer in terminal")}`,
  });
  await shot(page, {
    name: "companion-poke",
    url: `${APP}/?view=companion`,
    width: 400,
    height: 470,
    before: `${desktop} ${clickByText("button", "Answer in terminal")} await new Promise((r) => setTimeout(r, 400)); ${clickByText("button", "Answer in terminal")} await new Promise((r) => setTimeout(r, 400)); ${click("button.pip")}`,
  });
  // Leave the demo's storage as it was.
  await shot(page, { name: "_reset", url: APP, width: 380, height: 200, before: "localStorage.clear();" });
  rmSync(path.join(OUT, "_reset.png"));
  page.close();
} finally {
  const exited = new Promise((r) => chrome.once("exit", r));
  chrome.kill();
  await exited;
  rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
}
