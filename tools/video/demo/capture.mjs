// Records real console footage for the demo videos: a headless Edge drives the running console and a
// CDP screencast saves every changed frame with its time, plus where the pointer clicked.
//   node tools/video/demo/capture.mjs 418 [shot ...]     console on 8418, video server on 5430
// Output: tools/video/out/demo/<video>/<shot>/index.json + fNNNNN.jpg
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const OUT = path.join(HERE, "..", "out", "demo");
const BASE = "http://127.0.0.1:8418", PAGES = "http://127.0.0.1:5430/tools/video/demo";
const EDGE = "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe";
const PORT = 9340;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const DEMOS = JSON.parse(fs.readFileSync(path.join(HERE, "demos.json"), "utf8")).videos;

// ---------------------------------------------------------------- REST helper (same API the console uses)
const tokens = {};
async function api(persona, method, p, body) {
  if (!tokens[persona]) {
    const r = await fetch(`${BASE}/api/v1/auth/demo-login`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ username: persona }) });
    tokens[persona] = (await r.json()).token;
  }
  const r = await fetch(`${BASE}/api/v1${p}`, { method, headers: { "Content-Type": "application/json", Authorization: `Bearer ${tokens[persona]}` }, body: body ? JSON.stringify(body) : undefined });
  return r.json();
}

// ---------------------------------------------------------------- CDP
const prof = fs.mkdtempSync(path.join(os.tmpdir(), "mobius-cap-"));
const edge = spawn(EDGE, ["--headless=new", `--remote-debugging-port=${PORT}`, `--user-data-dir=${prof}`, "--window-size=1920,1080",
  "--hide-scrollbars", "--force-device-scale-factor=1", "--mute-audio", "--no-first-run", "about:blank"], { stdio: "ignore" });
let target;
for (let i = 0; i < 60 && !target; i++) {
  await sleep(250);
  try { target = (await (await fetch(`http://127.0.0.1:${PORT}/json/list`)).json()).find((t) => t.type === "page"); } catch {}
}
if (!target) throw new Error("headless Edge did not start");
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r));
let seq = 0;
const pending = new Map(), handlers = [];
ws.addEventListener("message", (ev) => {
  const m = JSON.parse(ev.data);
  if (m.id && pending.has(m.id)) { const { resolve, reject } = pending.get(m.id); pending.delete(m.id); m.error ? reject(new Error(m.error.message)) : resolve(m.result); }
  else if (m.method) handlers.forEach((h) => h(m));
});
const send = (method, params = {}) => new Promise((resolve, reject) => { const id = ++seq; pending.set(id, { resolve, reject }); ws.send(JSON.stringify({ id, method, params })); });
async function evaluate(expr) {
  const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}
await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1920, height: 1080, deviceScaleFactor: 1, mobile: false });

// ---------------------------------------------------------------- recorder
let rec = null;
handlers.push((m) => {
  if (m.method !== "Page.screencastFrame") return;
  send("Page.screencastFrameAck", { sessionId: m.params.sessionId }).catch(() => {});
  if (!rec) return;
  const name = `f${String(rec.frames.length).padStart(5, "0")}.jpg`;
  fs.writeFileSync(path.join(rec.dir, name), Buffer.from(m.params.data, "base64"));
  rec.frames.push([+(Date.now() / 1000 - rec.t0).toFixed(3), name]);
});
async function start(dir) {
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  rec = { dir, t0: Date.now() / 1000, frames: [], pointer: [] };
  await send("Page.startScreencast", { format: "jpeg", quality: 86, maxWidth: 1920, maxHeight: 1080, everyNthFrame: 1 });
  await evaluate("document.body && (document.body.dataset.rec = String(Math.random()))");   // forces a first frame
}
async function stop() {
  await sleep(400);
  await send("Page.stopScreencast");
  const r = rec; rec = null;
  r.duration = +(Date.now() / 1000 - r.t0).toFixed(3);
  fs.writeFileSync(path.join(r.dir, "index.json"), JSON.stringify({ duration: r.duration, frames: r.frames, pointer: r.pointer }));
  return r;
}
const now = () => (rec ? +(Date.now() / 1000 - rec.t0).toFixed(3) : 0);

// ---------------------------------------------------------------- actions
let pointer = [960, 540];
async function moveTo(x, y, ms = 650) {
  const [x0, y0] = pointer, steps = Math.max(8, Math.round(ms / 30));
  for (let i = 1; i <= steps; i++) {
    const k = i / steps, e = k < .5 ? 2 * k * k : 1 - Math.pow(-2 * k + 2, 2) / 2;
    const px = x0 + (x - x0) * e, py = y0 + (y - y0) * e;
    await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: px, y: py });
    rec?.pointer.push([now(), Math.round(px), Math.round(py), 0]);
    await sleep(ms / steps);
  }
  pointer = [x, y];
}
// finds the smallest visible element whose text matches, scrolls it into view, returns its centre
const FIND = (text, sel, exact) => `(() => {
  const want = ${JSON.stringify(text)}.toLowerCase();
  const els = [...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => {
    const r = e.getBoundingClientRect(); if (!r.width || !r.height) return false;
    const t = (e.innerText || e.value || e.getAttribute("aria-label") || "").trim().toLowerCase();
    return ${exact ? "t === want" : "t.includes(want)"};
  });
  const drawer = els.filter((e) => e.closest(".drawer"));
  const pick = (drawer.length ? drawer : els).sort((a, b) => (a.innerText || "").length - (b.innerText || "").length)[0];
  if (!pick) return null;
  pick.scrollIntoView({ block: "center", inline: "nearest" });
  const r = pick.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()`;
async function click(text, { sel = "button, a, [role=tab], tr.click, label, input", exact = false, wait = 900, optional = false } = {}) {
  let at = null;
  for (let i = 0; i < 40 && !at; i++) { at = await evaluate(FIND(text, sel, exact)); if (!at) await sleep(250); }
  if (!at) { if (optional) return false; throw new Error(`no element with text "${text}"`); }
  await sleep(250);
  await moveTo(at[0], at[1]);
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
  rec?.pointer.push([now(), Math.round(at[0]), Math.round(at[1]), 1]);
  await sleep(wait);
  return true;
}
async function clickSel(css, wait = 700) {
  const at = await evaluate(`(() => { const e = document.querySelector(${JSON.stringify(css)}); if (!e) return null; e.scrollIntoView({ block: "center" }); const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
  if (!at) throw new Error(`no element ${css}`);
  await sleep(200); await moveTo(at[0], at[1]);
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
  rec?.pointer.push([now(), Math.round(at[0]), Math.round(at[1]), 1]);
  await sleep(wait);
}
async function typeInto(css, text) {
  await clickSel(css, 200);
  await evaluate(`(() => { const e = document.querySelector(${JSON.stringify(css)}); e.focus(); e.select && e.select(); })()`);
  for (const ch of text) { await send("Input.insertText", { text: ch }); await sleep(60); }
  await sleep(500);
}
async function waitFor(expr, ms = 60000) {
  const end = Date.now() + ms;
  while (Date.now() < end) { try { if (await evaluate(expr)) return true; } catch {} await sleep(300); }
  throw new Error("timed out waiting for " + expr.slice(0, 80));
}
const hasText = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`;
async function nav(url) { await send("Page.navigate", { url }); await sleep(600); await waitFor("document.readyState === 'complete'"); await sleep(700); }
async function scrollDrawerTo(text, ms = 1600) {
  await evaluate(`(() => { const d = document.querySelector(".drawer"); const box = d && ([d, ...d.querySelectorAll("*")].find((e) => e.scrollHeight > e.clientHeight + 20 && getComputedStyle(e).overflowY !== "visible") || d);
    const el = [...(d ? d.querySelectorAll("*") : [])].find((e) => e.children.length < 3 && (e.innerText || "").includes(${JSON.stringify(text)}));
    if (!box || !el) return 0; const goal = box.scrollTop + el.getBoundingClientRect().top - box.getBoundingClientRect().top - 140; const from = box.scrollTop, t0 = performance.now();
    return new Promise((res) => { const tick = () => { const k = Math.min(1, (performance.now() - t0) / ${ms}); const e = k < .5 ? 2*k*k : 1 - Math.pow(-2*k+2, 2)/2; box.scrollTop = from + (goal - from) * e; k < 1 ? setTimeout(tick, 16) : res(1); }; tick(); }); })()`);
  await sleep(300);
}
async function scrollPage(px, ms = 1400) {
  await evaluate(`new Promise((res) => { const box = document.querySelector("main") && document.querySelector("main").scrollHeight > document.querySelector("main").clientHeight ? document.querySelector("main") : document.scrollingElement;
    const from = box.scrollTop, t0 = performance.now(); const tick = () => { const k = Math.min(1, (performance.now() - t0) / ${ms}); const e = k < .5 ? 2*k*k : 1 - Math.pow(-2*k+2, 2)/2; box.scrollTop = from + ${px} * e; k < 1 ? setTimeout(tick, 16) : res(1); }; tick(); })`);
  await sleep(300);
}
async function scrollToCard(title, ms = 1500) {
  await evaluate(`(() => { const h = [...document.querySelectorAll(".card h3, .card header, .card .title, h3, h2")].find((e) => (e.innerText || "").trim().startsWith(${JSON.stringify(title)}));
    const box = document.querySelector("main") && document.querySelector("main").scrollHeight > document.querySelector("main").clientHeight ? document.querySelector("main") : document.scrollingElement;
    if (!h) return 0; const goal = box.scrollTop + h.getBoundingClientRect().top - 90, from = box.scrollTop, t0 = performance.now();
    return new Promise((res) => { const tick = () => { const k = Math.min(1, (performance.now() - t0) / ${ms}); const e = k < .5 ? 2*k*k : 1 - Math.pow(-2*k+2, 2)/2; box.scrollTop = from + (goal - from) * e; k < 1 ? setTimeout(tick, 16) : res(1); }; tick(); }); })()`);
  await sleep(400);
}
async function clickRowIn(title, wait = 1800) {
  const at = await evaluate(`(() => { const h = [...document.querySelectorAll(".card h3, .card header, .card .title, h3, h2")].find((e) => (e.innerText || "").trim().startsWith(${JSON.stringify(title)}));
    const card = h && h.closest(".card"); const row = card && card.querySelector("tr.click"); if (!row) return null; row.scrollIntoView({ block: "center" }); const r = row.getBoundingClientRect(); return [r.left + Math.min(300, r.width / 2), r.top + r.height / 2]; })()`);
  if (!at) return false;
  await sleep(300); await moveTo(at[0], at[1]);
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: at[0], y: at[1], button: "left", clickCount: 1 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: at[0], y: at[1], button: "left", clickCount: 1 });
  rec?.pointer.push([now(), Math.round(at[0]), Math.round(at[1]), 1]);
  await sleep(wait); return true;
}
async function signIn(persona, label) {
  await nav(`${BASE}/favicon.svg`);
  await evaluate(`localStorage.removeItem("mobius_token"); localStorage.setItem("mobius_theme", "light"); sessionStorage.clear(); true`);
  await nav(`${BASE}/?theme=light&s=${Date.now()}#/login`);
  await click(label, { wait: 1800 });
}
async function goto(hashPath) {
  if ((await evaluate("location.origin")) !== BASE) { await nav(`${BASE}/?theme=light&s=${Date.now()}${hashPath}`); await sleep(800); return; }
  await evaluate(`location.hash = ${JSON.stringify(hashPath)}; true`); await sleep(1500);
}

// ---------------------------------------------------------------- shared state between shots
const STATE_FILE = path.join(OUT, "state.json");
const S = fs.existsSync(STATE_FILE) ? JSON.parse(fs.readFileSync(STATE_FILE, "utf8")) : {};
const save = () => fs.writeFileSync(STATE_FILE, JSON.stringify(S, null, 1));
const latestRun = async () => (await api("red.operator", "GET", "/red/campaigns")).runs?.[0];

// ---------------------------------------------------------------- shots
const SHOTS = {
  async title(v) {
    const d = DEMOS[v];
    await nav(`${PAGES}/card.html?course=${encodeURIComponent(d.course)}&team=${encodeURIComponent(d.team)}&accent=${encodeURIComponent(d.accent)}&title=${encodeURIComponent(d.title)}`);
    await evaluate("document.fonts.ready.then(() => true)"); await sleep(1200);
  },
  async terminal(v) {
    await nav(`${PAGES}/terminal.html`);
    await evaluate("document.fonts.ready.then(() => true)");
    const note = { 418: "single-process layout on this laptop; the defence uses: docker compose up -d", 411: "Blue starts with the platform (docker compose service 'blue' at the defence)", 419: "GRC starts with the platform (docker compose service 'grc' at the defence)" }[v];
    await evaluate(`window.run(${JSON.stringify({ cmd: "py mobius.py", note, lines: S.startup })})`);
    await sleep(1500);
  },

  // ---------------- CNC 418
  async "red-login"() { await signIn("red.operator", "Red Team Operator"); await goto("#/red?tab=campaign"); await sleep(1500); await moveTo(900, 520, 900); await sleep(1500); },
  async "red-launch"() {
    await goto("#/red?tab=campaign");
    const checked = await evaluate(`(() => { const b = document.querySelector('input[aria-label="select pay-portal"]'); return b ? b.checked : null; })()`);
    if (checked === false) await clickSel('input[aria-label="select pay-portal"]');
    const before = (await latestRun())?.run_id;
    await click("Launch campaign", { wait: 1200 });
    const end = Date.now() + 240000;
    for (;;) { const r = await latestRun(); if (r && r.run_id !== before && r.status !== "running") { S.run = r.run_id; save(); break; } if (Date.now() > end) throw new Error("campaign did not finish"); await sleep(1000); }
    await sleep(2500);
  },
  async "red-chain"() {
    await goto("#/red?tab=findings"); await sleep(1200);
    await click("administrator session takeover", { sel: "tr.click", wait: 1800 });
    await scrollDrawerTo("Attack chain", 1800); await sleep(2500);
    await click("Close", { exact: true, wait: 600 });
  },
  async "red-gate"() { await goto("#/red?tab=gate"); await sleep(2000); await scrollPage(380, 1800); await sleep(2000); },
  async "red-guard"() {
    await goto("#/red?tab=guard"); await sleep(1400);
    await typeInto('input[aria-label="URL to test"]', "http://8.8.8.8");
    await click("Test this URL", { wait: 2200 });
    await waitFor(hasText("REFUSED"), 15000); await sleep(1500);
  },
  async "red-handoff"() {
    await goto("#/red?tab=findings"); await sleep(1200);
    await scrollPage(520, 1200);
    const rowText = await evaluate(`(() => { const r = [...document.querySelectorAll("tr.click")].find((t) => !/session takeover|chain/i.test(t.innerText)); return r ? r.innerText.split("\\n").find((x) => x.trim().length > 12) : null; })()`);
    await click(rowText.trim().slice(0, 40), { sel: "tr.click", wait: 1600 });
    await scrollDrawerTo("GRC response", 1400); await sleep(2600);
    await click("Close", { exact: true, wait: 500 });
    const stored = await api("ciso", "GET", `/findings?run_id=${S.run}`);
    const f = (stored.findings || []).find((x) => x.chain_steps?.length) || stored.findings?.[0];
    const risks = await api("ciso", "GET", "/grc/risks");
    const risk = (risks.risks || []).find((r) => (r.asset_hostname || r.asset || "").includes("pay-portal")) || risks.risks?.[0];
    await nav(`${PAGES}/json.html`);
    await evaluate(`window.show(${JSON.stringify({ tag: "API-03", title: "Red → GRC: a verified finding, as GRC stored it", sub: `GET /api/v1/findings?run_id=${S.run}  ·  ${stored.count} findings delivered`,
      panes: [{ label: "finding (schema finding.schema.json)", data: f }, { label: "GRC risk register entry after the delivery", data: risk }] })})`);
    await sleep(1800); await evaluate("window.scrollAll(9)"); await sleep(1200);
  },
  async "grc-after-red"() { await signIn("ciso", "CISO / Risk Owner"); await goto("#/grc?tab=risk"); await sleep(2200); await moveTo(700, 560, 1000); await sleep(2500); },

  // ---------------- CNC 411
  async "blue-telemetry"() { await signIn("soc.analyst", "SOC Analyst"); await goto("#/blue?tab=telemetry"); await sleep(2000); await scrollPage(420, 2000); await sleep(1500); },
  async "blue-incident"() {
    await goto("#/blue?tab=incidents"); await sleep(1500);
    await click("Exploit Public-Facing", { sel: "tr.click", wait: 2200 }); await sleep(1500);
  },
  async "blue-xai"() {
    if (!(await evaluate("!!document.querySelector('.drawer')"))) { await goto("#/blue?tab=incidents"); await click("Exploit Public-Facing", { sel: "tr.click", wait: 2000 }); }
    await scrollDrawerTo("Feature contributions", 1800); await sleep(3500);
  },
  async "blue-approve"() {
    const pendingBox = await evaluate(hasText("Approve and execute"));
    if (pendingBox) {
      await scrollDrawerTo("Your decision is needed", 1200);
      await typeInto('.drawer input[placeholder^="Justification"]', "Exploit confirmed by the SHAP evidence; block the attacker.");
      await click("Approve and execute", { wait: 2500 });
    } else {
      await scrollDrawerTo("Containment", 1400); await sleep(2500);
      await click("Close", { exact: true, wait: 500 });
    }
    await goto("#/blue?tab=soar"); await sleep(2200); await scrollPage(300, 1500); await sleep(1500);
  },
  async "blue-spoof"() {
    await goto("#/blue?tab=sim"); await sleep(1500);
    await click("Attack that spoofs the gateway address", { wait: 3500 });
    await goto("#/blue?tab=incidents"); await sleep(2000);
    await waitFor(hasText("10.20.255.254"), 20000);
    await click("10.20.255.254", { sel: "tr.click", wait: 2200 });
    await scrollDrawerTo("blocked", 1200); await sleep(2500);
    await click("Close", { exact: true, wait: 500 });
  },
  async "blue-patch"() {
    await goto("#/blue?tab=patch"); await sleep(1500);
    const has = await evaluate(hasText("blocked by the patch") + " || document.querySelectorAll('table tr').length > 6");
    if (!has) { await click("Deploy virtual patches and re-test", { wait: 6000 }); }
    await sleep(1500); await scrollPage(420, 1800); await sleep(1800);
  },
  async "blue-model"() { await goto("#/blue?tab=detection"); await sleep(2200); await scrollPage(380, 1800); await sleep(2000); },
  async "blue-handoff"() {
    await goto("#/blue?tab=incidents"); await sleep(1500);
    await click("Exploit Public-Facing", { sel: "tr.click", wait: 2000 });
    const canResolve = await evaluate(hasText("Resolve, keep containment"));
    if (canResolve) { await scrollDrawerTo("Resolve, keep containment", 1000); await click("Resolve, keep containment", { wait: 2200 }); await click("Exploit Public-Facing", { sel: "tr.click", wait: 2000 }); }
    await scrollDrawerTo("Sent to GRC (API-04)", 1400); await sleep(2500);
    const got = await api("ciso", "GET", `/incidents?run_id=${S.run}`);
    const inc = got.incidents?.[0];
    S.incident = inc?.incident_id; save();
    await nav(`${PAGES}/json.html`);
    await evaluate(`window.show(${JSON.stringify({ tag: "API-04", title: "Blue → GRC: the incident, as GRC received it", sub: `GET /api/v1/incidents?run_id=${S.run}  ·  validated against incident.schema.json`,
      panes: [{ label: "incident (schema incident.schema.json)", data: inc }] })})`);
    await sleep(1800); await evaluate("window.scrollAll(10)"); await sleep(1200);
  },

  // ---------------- CNC 419
  async "grc-exec"() { await signIn("ciso", "CISO / Risk Owner"); await goto("#/grc?tab=exec"); await sleep(2200); await scrollPage(380, 1800); await sleep(1500); },
  async "grc-ingest"() {
    await goto("#/grc?tab=reg"); await sleep(1500);
    await click("Use the bundled sample circular", { wait: 5000 });
    await sleep(1500); await scrollPage(420, 1800); await sleep(1500);
  },
  async "grc-conflict"() {
    await goto("#/grc?tab=conf"); await sleep(2000);
    const can = await evaluate(hasText("Propose this resolution"));
    if (can) { await click("Propose this resolution", { wait: 2500 }); }
    await sleep(1500);
  },
  async "grc-risk"() {
    await goto("#/grc?tab=risk"); await sleep(1800);
    await click("pay-portal", { sel: "tr.click", wait: 2200 });
    await scrollDrawerTo("Inputs", 1600); await sleep(2800);
    await click("Close", { exact: true, wait: 500 });
  },
  async "grc-json"() {
    const stored = await api("ciso", "GET", `/findings?run_id=${S.run}`);
    const f = (stored.findings || []).find((x) => x.chain_steps?.length) || stored.findings?.[0];
    const inc = (await api("ciso", "GET", `/incidents?run_id=${S.run}`)).incidents?.[0];
    await nav(`${PAGES}/json.html`);
    await evaluate(`window.show(${JSON.stringify({ tag: "API-03 · API-04", title: "What GRC received from Red and Blue", sub: `exercise run ${S.run}  ·  both validated against the frozen JSON Schemas`,
      panes: [{ label: "POST /api/v1/findings  (Red → GRC)", data: f }, { label: "POST /api/v1/incidents  (Blue → GRC)", data: inc }] })})`);
    await sleep(1800); await evaluate("window.scrollAll(10)"); await sleep(1200);
  },
  async "grc-optimise"() {
    await goto("#/grc?tab=treat"); await sleep(1800);
    await typeInto('input[aria-label="budget in USD"]', "250000");
    await click("Find the best portfolio", { wait: 4000 });
    await scrollPage(380, 1800); await sleep(2000);
  },
  async "grc-signoff"() {
    await goto("#/grc?tab=treat"); await sleep(1500);
    await scrollToCard("Sign-offs", 1600); await sleep(1200);
    if (await evaluate(`!!document.querySelector('input[placeholder^="Signed rationale"]')`)) {
      await typeInto('input[placeholder^="Signed rationale"]', "Keep PCI logs 12 months, pseudonymise personal data, then erase.");
      await click("Sign and approve", { wait: 2500 });
      await scrollToCard("Sign-offs", 1400);
    }
    await sleep(2500);
  },
  async "grc-bia"() {
    await goto("#/grc?tab=res"); await sleep(1800);
    await evaluate(`(() => { const e = document.querySelector('input[aria-label="rto"]'); e && e.scrollIntoView({ block: "center" }); return 1; })()`); await sleep(800);
    await typeInto('input[aria-label="rto"]', "300");
    await typeInto('input[aria-label="wrt"]', "240");
    await typeInto('input[aria-label="mtd"]', "480");
    await sleep(800);
    await waitFor(hasText("REJECTED"), 10000); await sleep(2500);
  },
  async "grc-aar"() {
    await goto("#/grc?tab=res"); await sleep(1500);
    await scrollToCard("Breach", 1800); await sleep(2500);
    await scrollToCard("After-action reviews", 1400); await sleep(1000);
    if (await clickRowIn("After-action reviews", 2200)) { await scrollDrawerTo("Recommendations", 1600); await sleep(2500); }
  },
};

// ---------------------------------------------------------------- run
const video = process.argv[2];
const only = process.argv.slice(3);
if (!DEMOS[video]) throw new Error("usage: capture.mjs 418|411|419 [shot ...]");
try {
  if (only.length) {   // a partial run starts in a fresh browser: sign in first, off camera
    const who = { 418: ["red.operator", "Red Team Operator"], 411: ["soc.analyst", "SOC Analyst"], 419: ["ciso", "CISO / Risk Owner"] }[video];
    await signIn(...who);
  }
  for (const sc of DEMOS[video].scenes) {
    if (only.length && !only.includes(sc.shot)) continue;
    const dir = path.join(OUT, video, sc.shot);
    console.log("shot", video, sc.shot);
    await start(dir);
    await SHOTS[sc.shot](video);
    const r = await stop();
    console.log(`   ${r.frames.length} frames, ${r.duration}s`);
  }
} finally {
  try { await send("Browser.close"); } catch {}
  setTimeout(() => process.exit(0), 300);
}
