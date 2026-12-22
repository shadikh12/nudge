// Starts a real, hidden Chrome for the checks.
import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

export const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const shots = process.argv[2] ? resolve(process.argv[2]) : null;
const profile = mkdtempSync(join(tmpdir(), "nudge-"));
const chrome = spawn("C:/Program Files/Google/Chrome/Application/chrome.exe",
  ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding", "--disable-background-timer-throttling", "--window-size=1440,900", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
const wsUrl = await new Promise((ok, no) => {
  let t = ""; chrome.stderr.on("data", d => { t += d; const m = t.match(/ws:\/\/\S+/); if (m) ok(m[0]); });
  setTimeout(() => no(new Error("Chrome did not start: " + t)), 15000);
});
const ws = new WebSocket(wsUrl); await new Promise(r => ws.onopen = r);
let n = 0; const wait = new Map(), listeners = [];
ws.onmessage = m => { const d = JSON.parse(m.data); if (d.id) { const w = wait.get(d.id); wait.delete(d.id); d.error ? w[1](new Error(JSON.stringify(d.error))) : w[0](d.result); } else listeners.forEach(f => f(d)); };
const send = (method, params = {}, sessionId) => new Promise((a, b) => { wait.set(++n, [a, b]); ws.send(JSON.stringify({ id: n, method, params, sessionId })); });

let bad = 0;
export const check = (name, ok, extra = "") => { if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : "  " + extra}`); };
export const sleep = ms => new Promise(r => setTimeout(r, ms));

// Every check gets its own empty browser, so work saved by one is not seen by another.
export const fresh = async () => (await send("Target.createBrowserContext")).browserContextId;
export async function tab(url, w = 2000, h = 900, context) {
  const browserContextId = context || await fresh();
  const { targetId } = await send("Target.createTarget", { url: "about:blank", newWindow: true, browserContextId });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const s = (m, p) => send(m, p, sessionId), log = [], net = [];
  listeners.push(d => { if (d.sessionId !== sessionId) return;
    if (d.method === "Network.requestWillBeSent" && /^(https?|wss?):/.test(d.params.request.url)) net.push(d.params.request.url);
    if (d.method === "Network.loadingFailed" && d.params.blockedReason) net.blocked = (net.blocked || 0) + 1;
    if (d.method === "Runtime.exceptionThrown") log.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text); });
  await Promise.all([s("Page.enable"), s("Runtime.enable"), s("Network.enable"), s("DOM.enable")]);
  await s("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: false });
  await s("Emulation.setScrollbarsHidden", { hidden: true });
  // Saved pages must be compared without the internet on both sides (the real page could still fetch fonts).
  await s("Network.setBlockedURLs", { urls: ["http://*", "https://*"] });
  await s("Page.navigate", { url });
  const js = async e => { const r = await s("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
  const until = async (e, what) => { for (let i = 0; i < 100; i++) { if (await js(e).catch(() => false)) return; await sleep(80); } throw new Error("waited too long for: " + what + " / " + await js("document.body.innerText.slice(0,600)")); };
  await until("document.readyState==='complete'", "page load");
  const shot = async name => { if (shots) writeFileSync(join(shots, name + ".png"), Buffer.from((await s("Page.captureScreenshot")).data, "base64")); };
  return { s, js, until, shot, log, net, downloads: downloadPath => send("Browser.setDownloadBehavior", { behavior: "allow", browserContextId, downloadPath }), close: () => send("Target.closeTarget", { targetId }) };
}
export const LOADED = "document.querySelectorAll('.frame.on iframe').length===2 && [...document.querySelectorAll('.frame.on iframe')].every(f=>f.contentDocument?.readyState==='complete'&&f.contentDocument.body?.childElementCount)";
export const nudge = pathToFileURL(join(root, "nudge.html")).href;

export async function pick(t, folder, input = "folder") {
  const { root: r } = await t.s("DOM.getDocument"); const { nodeId } = await t.s("DOM.querySelector", { nodeId: r.nodeId, selector: "#" + input });
  await t.s("DOM.setFileInputFiles", { nodeId, files: [folder] });
}

export async function run(jobs) {
  // "node checks/step3.mjs <pictures folder> <names>" runs only the named checks.
  if (process.argv[3]) jobs = Object.fromEntries(process.argv[3].split(",").map(k => [k, jobs[k]]));
  const stop = setTimeout(() => { console.log("FAIL took too long"); chrome.kill(); process.exit(1); }, 55000);
  await Promise.all(Object.entries(jobs).map(([k, f]) => f().catch(e => check(k, false, e.message))));
  clearTimeout(stop); await send("Browser.close").catch(() => {}); await sleep(400);
  try { rmSync(profile, { recursive: true, force: true }); } catch {}
  console.log(bad ? `${bad} problem(s)` : "all good"); process.exit(bad ? 1 : 0);
}
