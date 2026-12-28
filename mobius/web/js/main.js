// Shell: sign-in, sidebar built from the signed-in role's permissions, hash routing, and Mission control.
import { h, mount, api, state, can, needsRole, logout, toast, act, card, tile, pageHead, table, status, fmt, note, jobLog, badge, icon, theme, TEAM, mono, loading, loadError, reveal, field, need, FieldError, closeLayers } from "./core.js";
import { loopDiagram, gauge } from "./charts.js";
import { redView } from "./views/red.js";
import { blueView } from "./views/blue.js";
import { grcView } from "./views/grc.js";
import { purpleView } from "./views/purple.js";
import { adminView } from "./views/admin.js";

const LOGO = '<svg viewBox="0 0 256 256" aria-hidden="true"><path d="M147.5 175.44 L149.2 173.19 L150.85 170.89 L152.44 168.55 L153.98 166.16 L155.46 163.74 L156.88 161.28 L158.23 158.79 L159.53 156.27 L160.76 153.72 L161.93 151.14 L163.03 148.54 L164.07 145.92 L165.04 143.29 L165.94 140.63 L166.77 137.97 L167.53 135.3 L168.21 132.62 L168.83 129.94 L169.38 127.26 L169.85 124.58 L170.25 121.91 L170.58 119.25 L170.84 116.59 L171.02 113.96 L171.13 111.33 L171.18 108.73 L171.14 106.15 L171.04 103.6 L170.87 101.08 L170.63 98.58 L170.32 96.12 L169.94 93.7 L169.49 91.32 L168.97 88.97 L168.39 86.68 L167.75 84.43 L167.04 82.22 L166.28 80.07 L165.45 77.98 L164.56 75.94 L163.61 73.96 L162.61 72.04 L161.56 70.19 L160.45 68.4 L159.29 66.67 L158.09 65.02 L156.83 63.44 L155.54 61.93 L154.2 60.49 L152.82 59.13 L151.4 57.85 L149.94 56.64 L148.46 55.52 L146.94 54.48 L145.39 53.52 L143.81 52.65 L142.21 51.85 L140.59 51.15 L138.95 50.53 L137.3 50 L135.63 49.56 L133.94 49.2 L132.25 48.93 L130.55 48.75 L128.85 48.67 L127.15 48.67 L125.45 48.75 L123.75 48.93 L122.06 49.2 L120.37 49.56 L118.7 50 L117.05 50.53 L115.41 51.15 L113.79 51.85 L112.19 52.65 L110.61 53.52 L109.06 54.48 L107.54 55.52 L106.06 56.64 L104.6 57.85 L103.18 59.13 L101.8 60.49 L100.46 61.93 L99.17 63.44 L97.91 65.02 L96.71 66.67 L95.55 68.4 L94.44 70.19 L93.39 72.04 L92.39 73.96 L91.44 75.94 L90.55 77.98 L89.72 80.07 L88.96 82.22 L88.25 84.43 L87.61 86.68 L87.03 88.97 L86.51 91.32 L86.06 93.7 L86.06 93.7" fill="none" stroke="currentColor" stroke-width="30" stroke-linecap="butt" stroke-linejoin="round"/><path d="M92.97 148.54 L94.07 151.14 L95.24 153.72 L96.47 156.27 L97.77 158.79 L99.12 161.28 L100.54 163.74 L102.02 166.16 L103.56 168.55 L105.15 170.89 L106.8 173.19 L108.5 175.44 L110.25 177.65 L112.05 179.81 L113.89 181.91 L115.79 183.96 L117.72 185.95 L119.69 187.89 L121.71 189.76 L123.76 191.58 L125.84 193.33 L127.95 195.01 L130.09 196.63 L132.26 198.18 L134.46 199.66 L136.67 201.06 L138.9 202.4 L141.15 203.66 L143.41 204.85 L145.69 205.96 L147.97 207 L150.25 207.96 L152.54 208.84 L154.83 209.65 L157.12 210.37 L159.4 211.02 L161.67 211.59 L163.93 212.08 L166.17 212.49 L168.4 212.81 L170.61 213.06 L172.8 213.24 L174.96 213.33 L177.09 213.34 L179.2 213.28 L181.27 213.14 L183.3 212.92 L185.3 212.63 L187.26 212.26 L189.17 211.82 L191.04 211.3 L192.86 210.71 L194.63 210.06 L196.35 209.33 L198.01 208.53 L199.61 207.67 L201.16 206.75 L202.64 205.76 L204.06 204.71 L205.42 203.6 L206.71 202.43 L207.93 201.2 L209.08 199.92 L210.15 198.59 L211.16 197.21 L212.08 195.78 L212.94 194.3 L213.71 192.79 L214.4 191.23 L215.02 189.63 L215.55 187.99 L216 186.32 L216.37 184.62 L216.66 182.89 L216.86 181.14 L216.97 179.36 L217 177.56 L216.94 175.74 L216.8 173.9 L216.57 172.05 L216.26 170.19 L215.86 168.32 L215.37 166.44 L214.79 164.56 L214.13 162.69 L213.39 160.81 L212.56 158.94 L211.65 157.07 L210.65 155.22 L209.57 153.38 L208.41 151.55 L207.17 149.74 L205.85 147.96 L204.45 146.19 L202.97 144.45 L201.42 142.74 L199.79 141.05 L198.09 139.4 L196.32 137.79 L194.48 136.21 L194.48 136.21" fill="none" stroke="currentColor" stroke-width="30" stroke-linecap="butt" stroke-linejoin="round"/><path d="M143.53 114.76 L140.73 114.42 L137.92 114.14 L135.09 113.93 L132.26 113.8 L129.42 113.73 L126.58 113.73 L123.74 113.8 L120.91 113.93 L118.08 114.14 L115.27 114.42 L112.47 114.76 L109.68 115.18 L106.91 115.66 L104.17 116.2 L101.45 116.82 L98.75 117.49 L96.09 118.24 L93.46 119.04 L90.87 119.91 L88.31 120.84 L85.8 121.83 L83.32 122.88 L80.9 123.98 L78.52 125.14 L76.19 126.35 L73.92 127.62 L71.7 128.93 L69.54 130.3 L67.44 131.71 L65.41 133.17 L63.43 134.67 L61.52 136.21 L59.68 137.79 L57.91 139.4 L56.21 141.05 L54.58 142.74 L53.03 144.45 L51.55 146.19 L50.15 147.96 L48.83 149.74 L47.59 151.55 L46.43 153.38 L45.35 155.22 L44.35 157.07 L43.44 158.94 L42.61 160.81 L41.87 162.69 L41.21 164.56 L40.63 166.44 L40.14 168.32 L39.74 170.19 L39.43 172.05 L39.2 173.9 L39.06 175.74 L39 177.56 L39.03 179.36 L39.14 181.14 L39.34 182.89 L39.63 184.62 L40 186.32 L40.45 187.99 L40.98 189.63 L41.6 191.23 L42.29 192.79 L43.06 194.3 L43.92 195.78 L44.84 197.21 L45.85 198.59 L46.92 199.92 L48.07 201.2 L49.29 202.43 L50.58 203.6 L51.94 204.71 L53.36 205.76 L54.84 206.75 L56.39 207.67 L57.99 208.53 L59.65 209.33 L61.37 210.06 L63.14 210.71 L64.96 211.3 L66.83 211.82 L68.74 212.26 L70.7 212.63 L72.7 212.92 L74.73 213.14 L76.8 213.28 L78.91 213.34 L81.04 213.33 L83.2 213.24 L85.39 213.06 L87.6 212.81 L89.83 212.49 L92.07 212.08 L94.33 211.59 L96.6 211.02 L98.88 210.37 L101.17 209.65 L103.46 208.84 L103.46 208.84" fill="none" stroke="currentColor" stroke-width="30" stroke-linecap="butt" stroke-linejoin="round"/></svg>';
const brand = () => h("div", { class: "brand" }, h("span", { class: "mark", html: LOGO }), h("div", {}, h("b", {}, "Mobius"), h("span", {}, "Red · Blue · GRC platform")));
const utc = () => `${new Date().toISOString().slice(0, 19).replace("T", " ")} UTC`;

const ROUTES = [
  { path: "/", label: "Mission control", group: "Platform", perm: "assets.read", view: overview, icon: "loop", team: "loop", eyebrow: "Platform · one closed loop" },
  { path: "/purple", label: "Purple loop and trace", group: "Platform", perm: "purple.view", view: purpleView, icon: "trace", team: "loop", eyebrow: "Platform · purple team" },
  { path: "/red", label: "Red operator console", group: "Workspaces", perm: "red.view", view: redView, course: "418", icon: "red", team: "red", eyebrow: "CNC 418 · Red team" },
  { path: "/blue", label: "SOC workbench", group: "Workspaces", perm: "blue.view", view: blueView, course: "411", icon: "blue", team: "blue", eyebrow: "CNC 411 · Blue team" },
  { path: "/grc", label: "CISO and compliance", group: "Workspaces", perm: "grc.view", view: grcView, course: "419", icon: "grc", team: "grc", eyebrow: "CNC 419 · Governance, risk, compliance" },
  { path: "/admin", label: "Admin and FinOps", group: "Governance", perm: "audit.view", view: adminView, icon: "admin", team: "admin", eyebrow: "Governance · platform" },
];
const PERSONA = { red_operator: ["red", "red"], soc_analyst: ["blue", "blue"], ciso: ["grc", "grc"], admin: ["admin", "admin"], auditor: ["eye", "loop"] };
let clockTimer = null;

// Below 880px the sidebar is a slide-in menu; above it the sidebar is always there and none of this applies.
const sideMenu = {
  toggle(open) {
    const app = document.getElementById("app"), was = app.classList.contains("nav-open");
    if (was === open) return;
    app.classList.toggle("nav-open", open);
    document.querySelector(".main-col").inert = open;                       // the page behind the menu cannot take focus
    document.querySelector(".menu-btn")?.setAttribute("aria-expanded", open);
    (open ? document.querySelector("#sidebar .nav a.active") || document.querySelector("#sidebar .nav a") : document.querySelector(".menu-btn"))?.focus();
  },
};
document.getElementById("nav-back").addEventListener("click", () => sideMenu.toggle(false));
document.addEventListener("keydown", (e) => { if (e.key === "Escape") sideMenu.toggle(false); });
matchMedia("(min-width: 881px)").addEventListener("change", (e) => { if (e.matches) sideMenu.toggle(false); });
// The address bar holds the route (#/grc), so the skip link moves focus itself instead of changing the hash.
document.querySelector(".skip").addEventListener("click", (e) => { e.preventDefault(); document.getElementById("main").focus(); });

function shell(active) {
  document.body.dataset.team = active.team;
  document.body.dataset.eyebrow = active.eyebrow;
  document.body.dataset.page = active.label;
  document.title = `${active.label} | Mobius`;
  const nav = h("nav", { class: "nav", "aria-label": "Main" });
  let group = "";
  for (const r of ROUTES.filter((r) => can(r.perm))) {
    if (r.group !== group) { group = r.group; nav.append(h("div", { class: "nav-group" }, group)); }
    nav.append(h("a", { href: `#${r.path}`, class: r === active ? "active" : "", "aria-current": r === active ? "page" : null, style: `--tc:${TEAM[r.team]}`, onClick: () => sideMenu.toggle(false) },
      icon(r.icon), r.label, r.course && h("small", {}, r.course)));
  }
  mount(document.getElementById("sidebar"),
    h("div", { class: "side-head" }, brand(), h("button", { class: "icon-btn close-menu", "aria-label": "Close menu", onClick: () => sideMenu.toggle(false) }, icon("close"))), nav,
    h("div", { class: "side-foot" }, h("div", { class: "lab", id: "lab-state" }, h("span", { class: "pulse off" }), "Checking the lab"), "Synthetic data only. Red can reach loopback and the lab subnet, nothing else."));
  const u = state.user;
  const themeBtn = h("button", { class: "icon-btn", "aria-label": "Switch between dark and light", title: "Dark or light",
    onClick: () => { const now = theme.toggle(); mount(themeBtn, icon(now === "dark" ? "sun" : "moon")); } }, icon(theme.get() === "dark" ? "sun" : "moon"));
  const clock = h("span", { class: "clock", title: "Every timestamp in the platform is UTC" }, utc());
  clearInterval(clockTimer);
  clockTimer = setInterval(() => { clock.textContent = utc(); }, 1000);
  mount(document.getElementById("topbar"),
    h("button", { class: "icon-btn menu-btn", "aria-label": "Open menu", "aria-expanded": "false", "aria-controls": "sidebar", onClick: () => sideMenu.toggle(true) }, icon("menu")),
    h("div", { class: "grow" }, h("span", { class: "crumb" }, active.group), h("b", {}, active.label)),
    clock, h("span", { id: "mode-badge" }), themeBtn,
    h("div", { class: "who" }, h("div", { class: "avatar", title: u.display_name, "aria-hidden": "true" }, u.display_name.split(" ").filter((w) => /^[A-Za-z]/.test(w)).map((w) => w[0]).slice(0, 2).join("")),
      h("div", {}, h("b", {}, u.display_name), h("span", {}, u.username))),
    h("button", { class: "icon-btn", "aria-label": "Sign out", title: "Sign out", onClick: logout }, icon("out")));
  systemState();
}

/** Mode badge and lab line. Also re-read after an action, because an administrator can change both. */
function systemState() {
  api.get("/health").then((hl) => {
    const lab = document.getElementById("lab-state");
    if (!lab) return;
    mount(document.getElementById("mode-badge"), badge(`${hl.mode} mode`, hl.mode === "integrated" ? "good" : "warn"));
    mount(lab, h("span", { class: `pulse ${hl.lab ? "" : "off"}` }), hl.lab ? h("span", {}, "Lab online · layout ", mono(hl.lab.variant)) : "Lab not in this process");
  }).catch(() => {});
}

let turn = 0, shown = null;
async function route() {
  const mine = ++turn;                                                      // a slower, older page load must not replace a newer one
  const main = document.getElementById("main");
  const path = (location.hash.replace(/^#/, "") || "/").split("?")[0];
  if (!state.user) {
    if (state.token) { try { state.user = await api.get("/auth/me"); } catch { state.token = null; } }
    if (mine !== turn) return;
    if (!state.user) { shown = null; return loginView(); }
  }
  document.getElementById("app").classList.remove("anon");
  if (path === "/login") { location.hash = `#/${state.user.home || ""}`; return; }
  const allowed = ROUTES.filter((r) => can(r.perm));
  const active = allowed.find((r) => r.path === path) || allowed.find((r) => r.path === `/${state.user.home}`) || allowed[0];
  document.getElementById("sidebar").hidden = false;
  document.getElementById("topbar").hidden = false;
  const asked = ROUTES.find((r) => r.path === path);
  if (asked && asked !== active) {                                          // say why another page opened instead of switching silently
    toast(`${state.user.role_title} cannot open ${asked.label}. Showing ${active.label} instead.`);
    history.replaceState(null, "", `${location.pathname}${location.search}#${active.path}`);
  }
  sideMenu.toggle(false);
  closeLayers();
  shell(active);
  if (shown !== active) { mount(main, loading()); window.scrollTo(0, 0); }  // the same page again keeps its content and scroll until the new one is ready
  main.setAttribute("aria-busy", "true");
  let view;
  try { view = await active.view(); } catch (e) { view = loadError("This page", e, route); }
  if (mine !== turn) return;
  mount(main, view);
  main.removeAttribute("aria-busy");
  shown = active;
  main.focus({ preventScroll: true });
}

async function loginView() {
  closeLayers();
  sideMenu.toggle(false);
  for (const id of ["sidebar", "topbar"]) { const el = document.getElementById(id); el.hidden = true; mount(el); }
  clearInterval(clockTimer);
  document.getElementById("app").classList.add("anon");
  document.body.dataset.team = "loop";
  document.title = "Sign in | Mobius";
  const [info, hl] = await Promise.all([api.get("/auth/personas").catch(() => ({ personas: [], demo_login: false })), api.get("/health").catch(() => null)]);
  const signIn = async (fn) => { const out = await fn(); state.token = out.token; state.user = out.user; localStorage.setItem("mobius_token", out.token); location.hash = `#/${out.user.home}`; route(); };
  const user = h("input", { name: "username", autocomplete: "username", autocapitalize: "none", spellcheck: "false" });
  const pass = h("input", { name: "password", type: "password", autocomplete: "current-password" });
  const peek = h("button", { type: "button", "aria-pressed": "false", onClick: () => { const show = pass.type === "password"; pass.type = show ? "text" : "password"; peek.setAttribute("aria-pressed", show); } }, "Show password");
  const form = h("form", { class: "stack", novalidate: true, onSubmit: (e) => { e.preventDefault(); act(e.submitter, async () => {
    need(user, (v) => v.trim(), "Enter your username.");
    need(pass, (v) => v, "Enter your password.");
    await signIn(() => api.post("/auth/login", { username: user.value.trim(), password: pass.value }).catch((err) => {
      throw err.status === 401 ? new FieldError(pass, "That username and password do not match. Check both and try again.") : err; }));
  }); } },
    field("Username", user), field("Password", pass), h("div", { class: "row" }, h("button", { type: "submit", class: "primary" }, "Sign in"), peek));
  const ring = loopDiagram([
    { step: "GRC", name: "Publishes what matters", value: "Criticality", color: TEAM.grc, api: "API-01 →" },
    { step: "Red", name: "Proves what is exploitable", value: "Evidence", color: TEAM.red, api: "API-02, API-03 →" },
    { step: "Blue", name: "Detects and contains", value: "Response", color: TEAM.blue, api: "API-04 →" },
    { step: "GRC", name: "Recalculates risk", value: "Decision", color: TEAM.grc }]);
  const row = (k, v) => [h("dt", {}, k), h("dd", {}, v)];
  const sys = h("dl", { class: "sys" },
    row("console", [`${location.host}  `, h("span", { class: "ok" }, hl ? "online" : "unreachable")]),
    hl && row("mode", `${hl.mode}, version ${hl.version}`),
    hl && row("lab", hl.lab ? `online, target layout "${hl.lab.variant}"` : "not in this process"),
    hl?.lab && row("targets", Object.entries(hl.lab.apps).map(([k, v]) => `${k} ${String(v).replace(/^https?:\/\//, "")}`).join("   ")),
    row("scope", "Red may reach 127.0.0.0/8, ::1 and 172.28.0.0/24. Nothing else."),
    row("data", "synthetic organisation, staff, assets and incidents"));
  mount(document.getElementById("main"), h("div", { class: "login" },
    h("div", { class: "login-hero" },
      brand(),
      h("div", {}, h("h1", {}, "Attack, defend and govern", h("br"), h("span", {}, "as one closed loop.")),
        h("p", { class: "lead" }, "Red proves which weaknesses can actually be exploited. Blue detects it, explains the alert and contains it safely. GRC recalculates risk from that evidence."),
        h("div", { style: "margin-top:34px" }, ring.el)),
      sys),
    h("div", { class: "login-panel" },
      h("div", {}, h("h2", {}, "Sign in"), h("p", { class: "muted", style: "margin-top:6px" }, "Choose a demo persona. One identity provider issues one signed token that every workspace accepts.")),
      info.demo_login && h("div", { class: "personas" }, info.personas.map((p) => {
        const [ic, team] = PERSONA[p.role] || ["eye", "loop"];
        return h("button", { class: "persona", style: `--tc:${TEAM[team]}`, onClick: (e) => act(e.currentTarget, () => signIn(() => api.post("/auth/demo-login", { username: p.username }))) },
          h("span", { class: "ic" }, icon(ic)), h("span", {}, h("b", {}, p.role_title), h("em", {}, p.username)), h("span", { class: "go", "aria-hidden": "true" }, icon("chev")));
      })),
      h("details", {}, h("summary", {}, "Sign in with a password"), form, h("p", { class: "faint small", style: "margin-top:8px" }, "Demo passwords are in mobius/data/demo_users.json")),
      h("p", { class: "faint small" }, "Everything here is synthetic. The organisation, its staff, its assets and its incidents do not exist."))));
}

// ------------------------------------------------------------ mission control
async function overview() {
  const [runs, health] = await Promise.all([api.get("/purple/runs").catch(() => ({ runs: [] })), api.get("/health")]);
  const latestRun = runs.runs.find((r) => r.summary);
  const latest = latestRun?.summary;
  const posture = can("grc.view") ? (await api.get("/grc/posture").catch(() => null))?.posture : null;
  const kpis = can("blue.view") ? (await api.get("/blue/incidents").catch(() => null))?.kpis : null;
  const red = can("red.view") ? (await api.get("/red/campaigns").catch(() => null))?.runs?.[0] : null;
  const trace = runs.runs[0] ? await api.get(`/purple/timeline?run_id=${runs.runs[0].run_id}`).catch(() => null) : null;

  const ring = loopDiagram([
    { step: "GRC", api: "API-01 asset criticality", name: "Publishes criticality", value: posture ? `${posture.risks} risks` : "-", color: TEAM.grc },
    { step: "Red", api: "API-02 tags · API-03 findings", name: "Attacks and proves", value: red ? `${red.findings} verified` : latest ? `${latest.red.verified} verified` : "-", color: TEAM.red },
    { step: "Blue", api: "API-04 incidents + KPIs", name: "Detects and contains", value: kpis ? `${kpis.incidents} incidents` : latest ? `${latest.blue.incidents} incidents` : "-", color: TEAM.blue },
    { step: "GRC", api: "residual risk + review", name: "Recalculates risk", value: posture ? `residual ${posture.mean_residual}` : latest ? `residual ${latest.grc.mean_residual[2]}` : "-", color: TEAM.grc }]);
  const logBox = h("div", {});
  const run = (btn) => act(btn, async () => {
    const out = await api.post("/purple/loop", { hostname: "pay-portal" });
    ring.setActive(0);
    mount(logBox, card("Closed loop running", jobLog(out.job_id, () => { ring.setActive(null); toast("Closed loop finished", "good"); setTimeout(route, 1200); },
      (line) => { const m = /^STEP (\d)/.exec(line.message); if (m) ring.setActive(Math.min(3, Number(m[1]) - 1)); }), { sub: out.run_id }));
    reveal(logBox);
  });

  const residual = posture?.mean_residual ?? latest?.grc.mean_residual[2] ?? null;
  const postureCard = card("Risk posture", h("div", {},
    gauge(residual, { label: "mean residual risk", note: "0 is no risk, 100 is the worst case" }),
    latest ? h("div", { class: "trio" },
      h("div", {}, h("b", {}, latest.grc.mean_residual[0]), h("span", {}, "before the exercise")),
      h("div", {}, h("b", {}, latest.grc.mean_residual[1]), h("span", {}, "after Red's proof")),
      h("div", {}, h("b", {}, latest.grc.mean_residual[2]), h("span", {}, "after Blue's response")))
      : h("div", { class: "trio" },
        h("div", {}, h("b", {}, posture?.mean_inherent ?? "-"), h("span", {}, "mean inherent")),
        h("div", {}, h("b", {}, posture ? fmt.usd(posture.residual_ale_usd) : "-"), h("span", {}, "loss / year")),
        h("div", {}, h("b", {}, posture?.pending_signoffs ?? "-"), h("span", {}, "to sign")))),
    { sub: posture ? posture.method_name : "sign in as CISO to see the register" });

  const feed = trace && trace.entries.length
    ? h("div", { class: "feed" }, trace.entries.slice(-40).reverse().map((e) => h("div", { class: "it", "data-stage": e.stage },
      h("time", {}, e.ts_utc.slice(11, 19)), h("i", {}), h("div", {}, e.title, h("small", {}, `${e.stage_title}${e.asset ? ` · ${e.asset}` : ""} · ${e.actor}`)))))
    : h("div", { class: "empty" }, "Nothing has happened yet. Run the closed loop to fill this feed.");

  return h("div", {},
    pageHead("Mission control", "Each team's output is the next team's input, and every hand-over is a real API call you can inspect.",
      can("purple.run") && h("button", { class: "primary", onClick: (e) => run(e.currentTarget) }, icon("play"), "Run the closed loop"),
      h("a", { class: "btn", href: "#/purple" }, "Open trace timeline")),
    needsRole("purple.run", "run the closed loop"),
    h("div", { class: "hero" }, card("Closed loop", ring.el, { sub: latestRun ? `last exercise ${latestRun.run_id}` : "no exercise yet" }), postureCard),
    logBox,
    latest ? h("div", { class: "grid g4" },
      tile("Verified findings", latest.red.verified, `${latest.red.chains} chains · ${latest.red.discarded} guesses discarded · 0 unverified`, null, "critical"),
      tile("Time to detect", fmt.secs(latest.blue.kpis.mttd_sec), `mean over ${latest.blue.incidents} incidents in the last loop`),
      tile("Virtual patches validated", latest.blue.patches_validated, `${latest.blue.not_patchable} findings need a code fix`, null, "good"),
      tile("Attacker after containment", latest.blue.attacker_after_containment.startsWith("blocked") ? "Blocked" : "Not blocked", latest.blue.attacker_after_containment, null,
        latest.blue.attacker_after_containment.startsWith("blocked") ? "good" : "warn"))
      : note("No closed-loop run yet. Sign in as the CISO or the administrator and press Run the closed loop."),
    h("div", { class: "grid g-main" },
      card("Live activity", feed, { flush: true, sub: trace ? `${trace.run_id}, newest first` : "" }),
      card("Exercise runs", table([
        { label: "Run", render: (r) => h("a", { class: "mono nowrap", href: `#/purple?run=${r.run_id}` }, r.run_id.replace("run-", "")) },
        { label: "Started", render: (r) => mono(fmt.time(r.first_utc)) },
        { label: "Entries", key: "entries", num: true },
        { label: "Chain", render: (r) => r.complete_chain ? badge("complete", "good") : badge("partial", "neutral") },
      ], runs.runs.slice(0, 7), { empty: "No exercise has run yet." }), { flush: true, sub: "one row per exercise run ID" })),
    card("Deployment", h("div", { class: "grid g3", style: "margin-bottom:0" },
      h("div", {}, h("h3", {}, "Mode"), h("p", { style: "margin-top:8px" }, status(health.mode === "integrated" ? "delivered" : "partial"), " ",
        health.mode === "integrated" ? "Integrated: subsystems call each other over live HTTP." : "Standalone: peer answers come from JSON fixtures.")),
      h("div", {}, h("h3", {}, "Lab targets"), h("div", { style: "margin-top:8px" }, health.lab ? Object.entries(health.lab.apps).map(([k, v]) => h("div", { class: "small" }, `${k}  `, mono(v))) : "not running in this process")),
      h("div", {}, h("h3", {}, "Safety"), h("p", { class: "small muted", style: "margin-top:8px" }, "Red can only reach loopback and the lab subnet. Every dataset is synthetic. A language model never decides a finding, a risk score or an approval.")))));
}

// Deep links for demos and for tools/screenshots.py:  /?demo=ciso&theme=light#/grc?tab=risk
// `demo` signs in as that persona through the same one-click demo sign-in the first page offers (the server decides whether it is enabled).
async function boot() {
  const q = new URLSearchParams(location.search);
  if (q.get("theme") === "light" || q.get("theme") === "dark") theme.apply(q.get("theme"));
  if (q.get("demo")) {
    try { const out = await api.post("/auth/demo-login", { username: q.get("demo") }); state.token = out.token; state.user = out.user; localStorage.setItem("mobius_token", out.token); } catch { /* fall through to the sign-in page */ }
  }
  window.addEventListener("hashchange", route);
  window.addEventListener("mobius:changed", systemState);
  route();
}
boot();
