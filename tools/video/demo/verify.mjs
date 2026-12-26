// Checks rendered demo videos in a headless Edge: duration, size, audio level, and a frame contact sheet.
//   node tools/video/demo/verify.mjs Team_Mobius_CNC418_Demo.mp4 ...
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe", PORT = 9342;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const prof = fs.mkdtempSync(path.join(os.tmpdir(), "mobius-check-"));
spawn(EDGE, ["--headless=new", `--remote-debugging-port=${PORT}`, `--user-data-dir=${prof}`, "--mute-audio", "--no-first-run", "--autoplay-policy=no-user-gesture-required",
  "http://127.0.0.1:5430/tools/video/demo/check.html"], { stdio: "ignore" });
let target;
for (let i = 0; i < 80 && !target; i++) { await sleep(250); try { target = (await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json()).find((t) => t.type === "page" && t.url.includes("check.html")); } catch {} }
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r));
let id = 0;
const evaluate = (expression) => new Promise((resolve, reject) => {
  const my = ++id;
  const on = (ev) => { const m = JSON.parse(ev.data); if (m.id !== my) return; ws.removeEventListener("message", on);
    m.result?.exceptionDetails ? reject(new Error(JSON.stringify(m.result.exceptionDetails.exception?.description || m.result.exceptionDetails))) : resolve(m.result?.result?.value); };
  ws.addEventListener("message", on);
  ws.send(JSON.stringify({ id: my, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
});
while (!(await evaluate("!!window.ready"))) await sleep(200);
for (const name of process.argv.slice(2)) console.log(JSON.stringify(await evaluate(`window.check(${JSON.stringify(name)}, 16)`)));
await evaluate("window.close(); true").catch(() => {});
process.exit(0);
