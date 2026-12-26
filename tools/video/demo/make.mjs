// Renders demo videos in a headless Edge: node tools/video/demo/make.mjs [--preview] 418 411 419
// Needs the video server on 5430. Output: tools/video/out/demo/Team_Mobius_CNC<v>_Demo.mp4
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", PORT = 9341;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const previewOnly = process.argv.includes("--preview");
const videos = process.argv.slice(2).filter((a) => /^\d{3}$/.test(a));
const prof = fs.mkdtempSync(path.join(os.tmpdir(), "mobius-render-"));
spawn(EDGE, ["--headless=new", `--remote-debugging-port=${PORT}`, `--user-data-dir=${prof}`, "--mute-audio", "--no-first-run",
  "--disable-background-timer-throttling", "--disable-renderer-backgrounding", "http://127.0.0.1:5430/tools/video/demo/render.html"], { stdio: "ignore" });
let target;
for (let i = 0; i < 80 && !target; i++) { await sleep(250); try { target = (await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json()).find((t) => t.type === "page" && t.url.includes("render.html")); } catch {} }
if (!target) throw new Error("render page did not open");
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r));
let id = 0;
const evaluate = (expression) => new Promise((resolve, reject) => {
  const my = ++id;
  const on = (ev) => { const m = JSON.parse(ev.data); if (m.id !== my) return; ws.removeEventListener("message", on);
    m.result?.exceptionDetails ? reject(new Error(JSON.stringify(m.result.exceptionDetails))) : resolve(m.result?.result?.value); };
  ws.addEventListener("message", on);
  ws.send(JSON.stringify({ id: my, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
});
while ((await evaluate("window.progress || ''")) !== "loaded") await sleep(300);
console.log("encoder support:", JSON.stringify(await evaluate(`VideoEncoder.isConfigSupported({ codec: "avc1.640028", width: 1920, height: 1080, bitrate: 3500000, framerate: 30 }).then((r) => r.supported)`)));
for (const v of videos) {
  const p = await evaluate(`window.preview(${JSON.stringify(v)}, 1)`);
  console.log(v, "plan:", JSON.stringify(p));
  if (previewOnly) continue;
  const name = `Team_Mobius_CNC${v}_Demo.mp4`;
  await evaluate(`window.done = null; window.render(${JSON.stringify(v)}, ${JSON.stringify(name)}); true`);
  let last = "";
  for (;;) {
    await sleep(5000);
    const done = await evaluate("window.done");
    const prog = await evaluate("window.progress");
    if (prog !== last) { console.log("  ", prog); last = prog; }
    if (done) { console.log(v, JSON.stringify(done)); break; }
  }
}
await evaluate("window.close(); true").catch(() => {});
process.exit(0);
