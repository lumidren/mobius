// Mobius console toolkit: one small file of helpers shared by every view.
// No framework and no build step: plain ES modules, so the browser runs exactly what is in the repo.

export const state = { user: null, token: localStorage.getItem("mobius_token") || null };

// ------------------------------------------------------------------ DOM
export function h(tag, attrs, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === null || v === undefined || v === false) continue;
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (k === "html") el.innerHTML = v;          // only ever used with trusted, static markup
    else if (k === "value") el.value = v;
    else if (v === true) el.setAttribute(k, "");
    else el.setAttribute(k, v);
  }
  for (const c of children.flat(Infinity)) {
    if (c === null || c === undefined || c === false) continue;
    el.append(c.nodeType ? c : document.createTextNode(String(c)));   // text nodes: API data is never parsed as HTML
  }
  return el;
}
export const frag = (...children) => { const f = document.createDocumentFragment(); f.append(...children.flat(Infinity).filter(Boolean)); return f; };
export function mount(target, ...children) { target.replaceChildren(...children.flat(Infinity).filter(Boolean)); return target; }

// ---------------------------------------------------------------- icons
const ICONS = {
  loop: "M12.00 10.26 L13.43 10.35 L14.82 10.61 L16.14 11.03 L17.35 11.60 L18.43 12.30 L19.34 13.11 L20.07 14.00 L20.59 14.93 L20.91 15.88 L21.00 16.81 L20.88 17.69 L20.55 18.49 L20.02 19.17 L19.32 19.72 L18.47 20.10 L17.49 20.31 L16.42 20.32 L15.29 20.13 L14.13 19.74 L12.99 19.16 L11.89 18.40 L10.86 17.47 L9.94 16.39 L9.15 15.20 L8.51 13.91 L8.04 12.58 L7.75 11.23 L7.63 9.89 L7.70 8.61 L7.95 7.41 L8.35 6.34 L8.90 5.42 L9.56 4.68 L10.32 4.13 L11.14 3.79 L12.00 3.68 L12.86 3.79 L13.68 4.13 L14.44 4.68 L15.10 5.42 L15.65 6.34 L16.05 7.41 L16.30 8.61 L16.37 9.89 L16.25 11.23 L15.96 12.58 L15.49 13.91 L14.85 15.20 L14.06 16.39 L13.14 17.47 L12.11 18.40 L11.01 19.16 L9.87 19.74 L8.71 20.13 L7.58 20.32 L6.51 20.31 L5.53 20.10 L4.68 19.72 L3.98 19.17 L3.45 18.49 L3.12 17.69 L3.00 16.81 L3.09 15.88 L3.41 14.93 L3.93 14.00 L4.66 13.11 L5.57 12.30 L6.65 11.60 L7.86 11.03 L9.18 10.61 L10.57 10.35Z",
  trace: "M3 12h4l3-8 4 16 3-8h4",
  red: "M12 3a9 9 0 100 18 9 9 0 000-18z M12 8a4 4 0 100 8 4 4 0 000-8z M12 1v4 M12 19v4 M1 12h4 M19 12h4",
  blue: "M12 3l8 3v6c0 4.5-3.2 8.3-8 9.5C7.2 20.3 4 16.5 4 12V6l8-3z M9 12l2 2 4-4",
  grc: "M9 3h6v3H9z M7 4.5H5V21h14V4.5h-2 M8.5 14l2.5 2.5 4.5-5",
  admin: "M4 6h10 M18 6h2 M4 12h4 M12 12h8 M4 18h12 M16 4v4 M10 10v4 M18 16v4",
  sun: "M12 4V2 M12 22v-2 M4 12H2 M22 12h-2 M5.6 5.6L4.2 4.2 M19.8 19.8l-1.4-1.4 M5.6 18.4l-1.4 1.4 M19.8 4.2l-1.4 1.4 M12 8a4 4 0 100 8 4 4 0 000-8z",
  moon: "M20 14.5A8 8 0 019.5 4a8 8 0 1010.5 10.5z",
  play: "M7 4l13 8-13 8z",
  eye: "M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z M12 9a3 3 0 100 6 3 3 0 000-6z",
  out: "M15 4h4v16h-4 M10 8l-4 4 4 4 M6 12h10",
  arrow: "M5 12h14 M13 6l6 6-6 6",
  loopback: "M20 7v4a4 4 0 01-4 4H5 M9 19l-4-4 4-4",
  chev: "M9 6l6 6-6 6",
  menu: "M4 7h16 M4 12h16 M4 17h16",
  close: "M6 6l12 12 M18 6L6 18",
};
/** A small line icon. Static markup from the table above, never from data. */
export function icon(name) {
  const t = document.createElement("template");
  t.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${ICONS[name] || ICONS.loop}"/></svg>`;
  return t.content.firstChild;
}
export const TEAM = { loop: "var(--accent)", red: "var(--team-red)", blue: "var(--team-blue)", grc: "var(--team-grc)", admin: "var(--ink-2)" };

// ---------------------------------------------------------------- theme
export const theme = {
  get: () => localStorage.getItem("mobius_theme") || "dark",
  apply: (name) => {
    document.documentElement.dataset.theme = name;
    localStorage.setItem("mobius_theme", name);
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", getComputedStyle(document.documentElement).getPropertyValue("--bg").trim());
  },
  toggle: () => { theme.apply(theme.get() === "dark" ? "light" : "dark"); return theme.get(); },
};
theme.apply(theme.get());

// ------------------------------------------------------------------ API
export class ApiError extends Error {
  constructor(status, body) { super(body?.error || `HTTP ${status}`); this.status = status; this.details = body?.details; }
}
async function call(method, path, body, extra = {}) {
  const headers = { ...(extra.headers || {}) };
  if (state.token) headers.Authorization = `Bearer ${state.token}`;
  let payload = body;
  if (body !== undefined && !(body instanceof Blob) && !(body instanceof ArrayBuffer)) { headers["Content-Type"] = "application/json"; payload = JSON.stringify(body); }
  const resp = await fetch(`/api/v1${path}`, { method, headers, body: payload })
    .catch(() => { throw new ApiError(0, { error: "cannot reach the Mobius server. Check that it is running, then try again" }); });
  if (extra.raw) return resp;
  const data = await resp.json().catch(() => ({}));
  if (resp.status === 401 && state.token) { logout(); throw new ApiError(401, { error: "session expired, sign in again" }); }
  if (!resp.ok) throw new ApiError(resp.status, data);
  return data;
}
export const api = {
  get: (path) => call("GET", path),
  post: (path, body = {}) => call("POST", path, body),
  upload: (path, file) => call("POST", path, file, { headers: { "Content-Type": file.type || "application/octet-stream", "X-Filename": file.name } }),
  download: async (path, filename) => {
    const resp = await call("GET", path, undefined, { raw: true });
    const url = URL.createObjectURL(await resp.blob());
    h("a", { href: url, download: filename }).click();
    setTimeout(() => URL.revokeObjectURL(url), 2000);
  },
};
export const can = (perm) => !!state.user && state.user.permissions.includes(perm);
export function logout() { state.user = null; state.token = null; localStorage.removeItem("mobius_token"); location.hash = "#/login"; }

// Which demo persona holds each action permission, so a page can say who may press a hidden button.
const ACTION_OWNER = {
  "red.run": ["Red Team Operator", "red.operator"],
  "blue.operate": ["SOC Analyst", "soc.analyst"], "blue.approve": ["SOC Analyst", "soc.analyst"],
  "purple.run": ["CISO / Risk Owner", "ciso"], "grc.edit": ["CISO / Risk Owner", "ciso"], "grc.signoff": ["CISO / Risk Owner", "ciso"],
  "chaos.run": ["Platform Administrator", "admin"], "admin.manage": ["Platform Administrator", "admin"],
};

/** Shown in place of an action the signed-in role may not take: says who can, with a one-click switch to that persona. */
export function needsRole(perm, action) {
  if (can(perm)) return null;
  const [title, username] = ACTION_OWNER[perm] || ["another role", ""];
  const mine = state.user?.role_title || "your role";
  const sw = username && h("button", { class: "sm", onClick: (e) => act(e.currentTarget, async () => {
    const out = await api.post("/auth/demo-login", { username });
    localStorage.setItem("mobius_token", out.token);
    location.reload();
  }) }, `Switch to ${title}`);
  return h("div", { class: "note warn role-note" },
    h("span", {}, `You are signed in as ${mine}, which can view this page but cannot ${action}. Only the ${title} can.`), sw);
}

/** Run an async action from a button: disables it, shows a spinner, and reports errors beside the field that caused them or as a toast. */
export async function act(button, fn, okMessage) {
  const spinner = h("span", { class: "spinner", "aria-hidden": "true" }), focused = button && document.activeElement === button;
  document.querySelectorAll(".toast.error").forEach((t) => t.remove());                       // a new try replaces the old complaint
  if (button) { button.disabled = true; button.setAttribute("aria-busy", "true"); button.prepend(spinner); }
  let problem = null;
  try { const out = await fn(); if (okMessage) toast(okMessage, "good"); return out; }
  catch (e) { problem = e; return null; }
  finally {
    if (button) { button.disabled = false; button.removeAttribute("aria-busy"); spinner.remove(); }
    if (problem instanceof FieldError) problem.show();
    else {
      if (problem) toast(problem.details?.length ? `${problem.message}: ${problem.details.join("; ")}` : problem.message, "error");
      if (focused && button.isConnected && document.activeElement === document.body) button.focus();   // disabling a button drops its focus
    }
  }
}

// ---------------------------------------------------------------- forms
let ids = 0;
const newId = (kind) => `${kind}-${++ids}`;
/** A control with its visible label above it. `hidden` keeps the label for screen readers only, for tight spots such as table cells. */
export function field(label, control, { hint, hidden } = {}) {
  control.id ||= newId("field");
  const help = hint && h("small", { id: newId("hint") }, hint);
  if (help) control.setAttribute("aria-describedby", help.id);
  return h("div", { class: "field" }, h("label", { for: control.id, class: hidden ? "vh" : null }, label), control, help);
}
/** A problem with one input. act() shows it under that input, moves focus there, and removes it as soon as the value is right. */
export class FieldError extends Error {
  constructor(input, message, test) { super(message); this.input = input; this.test = test; }
  show() {
    const { input } = this, before = input.getAttribute("aria-describedby");
    input.dispatchEvent(new Event("clear-error"));
    const text = h("span", { class: "field-error", id: newId("error"), role: "alert" }, this.message);
    input.after(text);
    input.setAttribute("aria-invalid", "true");
    input.setAttribute("aria-describedby", [text.id, before].filter(Boolean).join(" "));
    const clear = () => {
      text.remove(); input.removeAttribute("aria-invalid");
      if (before) input.setAttribute("aria-describedby", before); else input.removeAttribute("aria-describedby");
      input.removeEventListener("input", recheck); input.removeEventListener("clear-error", clear);
    };
    const recheck = () => { if (!this.test || this.test(input.value)) clear(); };
    input.addEventListener("input", recheck); input.addEventListener("clear-error", clear);
    input.focus();
  }
}
/** need(input, (value) => value.length > 3, "Say what is missing") stops an action before it reaches the server. */
export function need(input, test, message) { if (!test(input.value)) throw new FieldError(input, message, test); }
export const atLeast = (n) => (v) => v.trim().length >= n;

// ------------------------------------------------------------- formatting
export const fmt = {
  // every timestamp in the platform is UTC, and the console shows it as UTC (the clock in the top bar is UTC too)
  time: (utc) => utc ? String(utc).slice(11, 19) : "-",
  date: (utc) => utc ? `${String(utc).slice(0, 10)} ${String(utc).slice(11, 19)}` : "-",
  secs: (s) => s === null || s === undefined ? "-" : s < 1 ? `${Math.round(s * 1000)} ms` : s < 90 ? `${s.toFixed(1)} s` : s < 5400 ? `${(s / 60).toFixed(1)} min` : `${(s / 3600).toFixed(1)} h`,
  mins: (m) => m === null || m === undefined ? "-" : m < 120 ? `${m} min` : m < 2880 ? `${(m / 60).toFixed(m % 60 ? 1 : 0)} h` : `${(m / 1440).toFixed(m % 1440 ? 1 : 0)} d`,
  usd: (n) => n === null || n === undefined ? "-" : "$" + Math.round(n).toLocaleString("en-US"),
  usdSmall: (n) => "$" + Number(n || 0).toFixed(n < 0.01 ? 5 : 3),
  num: (n) => n === null || n === undefined ? "-" : Number(n).toLocaleString("en-US"),
  pct: (x, digits = 1) => x === null || x === undefined ? "-" : `${(x * 100).toFixed(digits)}%`,
  short: (id) => (id || "").slice(0, 8),
};

// ------------------------------------------------------------- components
const ICON = { good: "✓", warn: "!", serious: "▲", critical: "✕", info: "i", neutral: "•" };
export function badge(text, tone = "neutral") { return h("span", { class: `badge ${tone}` }, h("i", { "aria-hidden": "true" }, ICON[tone] || ICON.neutral), text); }
const SEVERITY_TONE = { critical: "critical", high: "serious", medium: "warn", low: "info", info: "neutral", Critical: "critical", High: "serious", Medium: "warn", Low: "good" };
export const severity = (s) => badge(s, SEVERITY_TONE[s] || "neutral");
const STATUS_TONE = {
  auto_contained: "good", contained: "good", resolved: "good", validated: "good", executed: "good", APPROVED: "good", compliant: "good", implemented: "good",
  delivered: "good", done: "good", notified: "good", SIGNED: "good", Equivalent: "good", recommended: "good",
  pending_approval: "warn", PENDING_CISO_APPROVAL: "warn", PENDING_LEGAL_REVIEW: "warn", partial: "warn", running: "warn", open: "warn", planned: "warn",
  deployed_unverified: "warn", escalated_uncertain: "warn", escalated: "warn", gap: "warn", DRAFT: "warn", Overlapping: "info", "Partially Overlapping": "warn",
  blocked_by_guardrail: "info", not_patchable: "info", "Framework-Specific": "neutral", none: "neutral", rolled_back: "neutral", elevated: "serious",
  denied: "critical", failed: "critical", failed_validation: "critical", REJECTED: "critical", overdue: "critical", drift: "critical", notified_late: "critical",
  budget_shortfall: "serious", objectives_unreachable: "critical",
};
export const status = (s) => badge(String(s ?? "none").replaceAll("_", " ").toLowerCase(), STATUS_TONE[s] || "neutral");
export const tier = (n) => h("span", { class: `tier t${n}`, title: `Criticality tier ${n}` }, n);
export const tags = (items) => (items || []).map((t) => h("span", { class: "tag" }, t));
export const mono = (text) => h("span", { class: "mono" }, text);

export function card(title, body, opts = {}) {
  return h("section", { class: `card ${opts.class || ""}` },
    title && h("header", {}, h("h2", {}, title), opts.sub && h("span", { class: "sub" }, opts.sub), opts.right && h("div", { class: "right" }, opts.right)),
    h("div", { class: `body ${opts.flush ? "flush" : ""}` }, body));
}
export function tile(label, value, note, unit, tone) {
  return h("div", { class: `tile ${tone || ""}` }, h("div", { class: "label" }, label), h("div", { class: "value" }, value, unit && h("small", {}, unit)), note && h("div", { class: "hint" }, note));
}
export function kv(pairs) {
  return h("dl", { class: "kv" }, pairs.filter(Boolean).map(([k, v]) => [h("dt", {}, k), h("dd", {}, v ?? "-")]));
}
export function pageHead(title, description, ...actions) {
  const eyebrow = document.body.dataset.eyebrow;
  return h("div", { class: "page-head" }, h("div", {}, eyebrow && h("div", { class: "eyebrow" }, eyebrow), h("h1", {}, title), description && h("p", {}, description)),
    actions.filter(Boolean).length ? h("div", { class: "actions" }, actions) : null);
}
export const note = (text, tone = "") => h("div", { class: `note ${tone}` }, text);
/** Says there is nothing here and, when `action` is given ([label, href]), where to go to change that. */
export const empty = (text, action) => h("div", { class: "empty" }, text, action && h("div", {}, h("a", { class: "btn", href: action[1] }, action[0])));
/** Placeholder blocks while a page or tab loads. They fade in late, so a fast answer never flashes. */
export const loading = () => h("div", { class: "skeleton", role: "status", "aria-label": "Loading" }, h("i"), h("i"), h("i"));
export const loadError = (what, e, retry) => h("div", { class: "note critical role-note", role: "alert" }, h("span", {}, `${what} could not load: ${e.message}.`), h("button", { class: "sm", onClick: retry }, "Try again"));
/** Scroll a freshly added block into view, without the animation when the system asks for less motion. */
export const reveal = (el) => el.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth", block: "start" });

// What a cell sorts by: severity words by how bad they are, then money, durations and plain numbers, then text. "-" always goes last.
const RANK = { critical: 4, high: 3, medium: 2, low: 1, info: 0 };
const UNIT = { ms: 0.001, s: 1, min: 60, h: 3600, d: 86400 };
function cellText(cell) {                         // what the cell says, without the symbols inside badges
  const copy = cell.cloneNode(true);
  copy.querySelectorAll('[aria-hidden="true"]').forEach((x) => x.remove());
  return copy.textContent.trim();
}
function sortValue(cell) {
  const t = cellText(cell);
  if (!t || t === "-" || t === "none") return null;
  const level = /^(critical|high|medium|low|info)\s*([\d.]*)$/i.exec(t);
  if (level) return RANK[level[1].toLowerCase()] * 1e6 + Number(level[2] || 0);
  const n = /^\$?([+-]?[\d,]*\.?\d+)\s*(ms|s|min|h|d|%|x)?$/.exec(t);
  return n ? Number(n[1].replaceAll(",", "")) * (UNIT[n[2]] ?? 1) : t.toLowerCase();
}
const compare = (a, b) => typeof a === "number" && typeof b === "number" ? a - b : typeof a === typeof b ? a.localeCompare(b, "en", { numeric: true }) : typeof a === "number" ? -1 : 1;
const remembered = new Map();                     // filter and sort per table, so they survive a refresh or a visit to another tab

/** columns: [{label, key | render(row), num, width, sort: false}]
 *  opts: onRow(row) opens a row; filter: "what to type" adds a search box; sort: false keeps the given order; empty: text for no rows. */
export function table(columns, rows, opts = {}) {
  if (!rows || !rows.length) return empty(opts.empty || "Nothing to show yet.");
  const memory = opts.filter ? `${location.hash.split("?")[0]}|${opts.filter}` : null;
  const view = (memory && remembered.get(memory)) || { q: "", col: -1, dir: 1 };
  if (memory) remembered.set(memory, view);
  const open = async (row, button) => {
    button.focus({ preventScroll: true });                                                // where the focus returns when the panel closes
    button.setAttribute("aria-busy", "true");
    try { await opts.onRow(row); } catch (e) { toast(`Could not open this row: ${e.message}`, "error"); }
    button.removeAttribute("aria-busy");
  };
  const lines = rows.map((row) => {
    const cells = columns.map((c) => h("td", { class: c.num ? "num" : "" }, c.render ? c.render(row) : row[c.key] ?? "-"));
    const button = opts.onRow && h("button", { class: "icon-btn row-open", "aria-label": `${opts.rowVerb || "Open"} ${opts.rowName ? opts.rowName(row) : cellText(cells[0])}`, onClick: () => open(row, button) }, icon("chev"));
    const el = h("tr", { class: opts.onRow ? "click" : "", onClick: opts.onRow ? (e) => { if (!e.target.closest("a, button, input, select")) open(row, button); } : null },
      cells, button && h("td", { class: "open" }, button));
    return { el, cells };
  });
  const canSort = (col) => opts.sort !== false && rows.length > 2 && col.sort !== false && col.label;
  const heads = columns.map((col, i) => h("th", { scope: "col", class: col.num ? "num" : "", style: col.width ? `width:${col.width}` : null },
    canSort(col) ? h("button", { class: "sort", onClick: () => {
      const first = typeof lines.map((l) => sortValue(l.cells[i])).find((v) => v !== null) === "number" ? -1 : 1;    // numbers and severities start with the largest
      if (view.col !== i) { view.col = i; view.dir = first; } else if (view.dir === first) view.dir = -first; else view.col = -1;     // third press: back to the original order
      apply();
    } }, col.label) : col.label || h("span", { class: "vh" }, "Status or action")));
  const body = h("tbody", {}, lines.map((l) => l.el));
  const count = h("span", { class: "faint small", role: "status" });
  const none = h("div", { class: "empty", hidden: true }, "No row matches this filter.", h("div", {}, h("button", { onClick: () => { search.value = view.q = ""; apply(); search.focus(); } }, "Clear the filter")));
  const search = opts.filter && h("input", { type: "search", value: view.q, placeholder: opts.filter, "aria-label": opts.filter, onInput: () => { view.q = search.value; apply(); } });
  function apply() {
    heads.forEach((th, i) => { if (i === view.col) th.setAttribute("aria-sort", view.dir > 0 ? "ascending" : "descending"); else th.removeAttribute("aria-sort"); });
    if (view.col < 0) body.append(...lines.map((l) => l.el));
    else {
      const keyed = lines.map((l) => [sortValue(l.cells[view.col]), l.el]);
      body.append(...keyed.sort(([a], [b]) => a === null || b === null ? (a === null) - (b === null) : view.dir * compare(a, b)).map(([, el]) => el));
    }
    if (!search) return;
    const words = view.q.toLowerCase().split(/\s+/).filter(Boolean);
    let shown = 0;
    for (const { el } of lines) { const text = el.textContent.toLowerCase(), hit = words.every((w) => text.includes(w)); el.hidden = !hit; shown += hit; }
    count.textContent = words.length ? `${shown} of ${rows.length} rows` : `${rows.length} rows`;
    none.hidden = shown > 0;
  }
  if (view.col >= columns.length) view.col = -1;
  if (view.col >= 0 || search) apply();
  const wrap = h("div", { class: "table-wrap" }, h("table", {}, h("thead", {}, h("tr", {}, heads, opts.onRow && h("th", { scope: "col", class: "open" }, h("span", { class: "vh" }, "Open")))), body), none);
  return search ? h("div", {}, h("div", { class: "table-tools" }, search, count), wrap) : wrap;
}

/** A set of tab buttons behaves as one stop for Tab; the arrow keys, Home and End move inside it (the WAI-ARIA tabs pattern). */
function arrowKeys(bar) {
  bar.addEventListener("keydown", (e) => {
    const all = [...bar.querySelectorAll('[role="tab"]')], at = all.indexOf(document.activeElement);
    const to = { ArrowRight: at + 1, ArrowDown: at + 1, ArrowLeft: at - 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key];
    if (at < 0 || to === undefined) return;
    e.preventDefault();
    all[(to + all.length) % all.length].focus();
  });
  return bar;
}
const select = (b, on) => { b.classList.toggle("active", on); b.setAttribute("aria-selected", on); b.tabIndex = on ? 0 : -1; };

let openTabs = null;
/** Load the open tab again after an action changed its data. The page, the scroll position and the filters stay where they are. */
export async function refresh() {
  if (openTabs?.pane.isConnected) await openTabs.reload();
  window.dispatchEvent(new Event("mobius:changed"));
}

export function tabs(items, initial) {
  const bar = arrowKeys(h("div", { class: "tabs", role: "tablist", "aria-label": "Views" }));
  const pane = h("div", { role: "tabpanel", id: newId("panel"), tabindex: "-1" });
  const key = `tab:${location.hash.split("?")[0]}`;
  const link = new URLSearchParams(location.hash.split("?")[1] || "");
  const linked = link.get("tab");                                                          // #/grc?tab=risk opens that tab
  let wantOpen = link.get("open"), latest = 0;
  let current = items.find((i) => i.id === (linked || initial || sessionStorage.getItem(key))) || items[0];
  const tabButton = (i, onClick) => h("button", { "data-id": i.id, id: `tab-${i.id}`, role: "tab", "aria-controls": pane.id, onClick }, i.label);
  async function load(item, quiet) {
    const mine = ++latest;                                                                 // when tabs are switched quickly, only the last one is drawn
    const hadFocus = pane.contains(document.activeElement);
    pane.setAttribute("aria-busy", "true");
    if (!quiet) { pane.style.minHeight = `${pane.offsetHeight}px`; mount(pane, loading()); }   // hold the height, so the page does not jump
    let content;
    try { content = await item.render(); } catch (e) { content = loadError("This tab", e, () => load(item)); }
    if (mine !== latest) return;
    mount(pane, content);
    pane.style.minHeight = "";
    pane.removeAttribute("aria-busy");
    if (hadFocus && !pane.contains(document.activeElement)) pane.focus({ preventScroll: true });
  }
  async function show(item) {
    current = item;
    sessionStorage.setItem(key, item.id);
    link.set("tab", item.id); link.delete("open");
    history.replaceState(null, "", `${location.pathname}${location.search}${location.hash.split("?")[0]}?${link}`);   // the address always names the open tab, so it can be shared or reloaded
    document.title = `${item.label} | ${document.body.dataset.page} | Mobius`;
    bar.querySelectorAll("button").forEach((b) => select(b, b.dataset.id === item.id));
    pane.setAttribute("aria-label", item.label);
    await load(item);
    if (wantOpen) {                                  // #/red?tab=findings&open=takeover opens the first row that mentions it (read-only: it only opens the detail panel)
      const row = [...pane.querySelectorAll("tbody tr.click")].find((r) => r.textContent.toLowerCase().includes(wantOpen.toLowerCase()));
      wantOpen = null;
      row?.click();
    }
  }
  openTabs = { pane, reload: () => load(current, true) };
  // items may carry a `group`: then the page gets two levels, a row of sections and, under it, only the tabs of the open section
  const groups = [];
  for (const i of items) { const name = i.group || ""; let g = groups.find((x) => x.name === name); if (!g) groups.push(g = { name, items: [] }); g.items.push(i); }
  if (groups.length < 2) {
    bar.append(...items.map((i) => tabButton(i, () => show(i))));
    show(current);
    return frag(bar, pane);
  }
  const sections = arrowKeys(h("div", { class: "tab-sections", role: "tablist", "aria-label": "Sections", style: `--n:${groups.length}` }));
  const lastIn = {};                                                                       // reopening a section returns to the tab last used in it
  const groupOf = (item) => groups.find((g) => g.items.includes(item));
  let drawn = null;
  function open(item) {
    const g = groupOf(item);
    lastIn[g.name] = item;
    sections.querySelectorAll("button").forEach((b) => select(b, b.dataset.group === g.name));
    if (drawn !== g) mount(bar, g.items.length > 1 ? g.items.map((i) => tabButton(i, () => open(i))) : null);   // keep the buttons inside one section, so the focus stays on them
    drawn = g;
    bar.hidden = g.items.length < 2;
    show(item);
  }
  sections.append(...groups.map((g) => h("button", { "data-group": g.name, role: "tab", "aria-controls": pane.id, onClick: () => open(lastIn[g.name] || g.items[0]) },
    h("b", {}, g.name), h("small", {}, g.items.length > 1 ? g.items.map((i) => i.label).join(" · ") : g.items[0].label))));
  open(current);
  return frag(sections, bar, pane);
}

/** Confirmations leave by themselves; errors stay until they are dismissed or the action is tried again. */
export function toast(message, tone = "") {
  const box = document.getElementById("toasts");
  const t = h("div", { class: `toast ${tone}`, "aria-live": tone === "error" ? "assertive" : null }, h("span", {}, message),
    h("button", { class: "icon-btn", "aria-label": "Dismiss", onClick: () => t.remove() }, icon("close")));
  box.append(t);
  while (box.children.length > 3) box.firstChild.remove();
  if (tone !== "error") setTimeout(() => t.remove(), 5000);
}

// -------------------------------------------------------------- overlays
// One stack for everything that opens over the page. The newest layer has the focus and answers Escape; what lies under it is inert,
// so neither Tab nor a screen reader can reach it. Closing gives the focus back to the control that opened it.
const layers = [];
function openLayer(back, focusOn, onClose) {
  const opener = document.activeElement, under = layers.at(-1)?.back || document.getElementById("app");
  const layer = { back, close: () => {
    if (!layers.includes(layer)) return;
    layers.splice(layers.indexOf(layer), 1);
    back.remove();
    under.inert = false;
    document.documentElement.classList.toggle("layered", layers.length > 0);
    (opener?.isConnected && opener !== document.body ? opener : document.getElementById("main")).focus({ preventScroll: true });
    onClose?.();
  } };
  back.addEventListener("click", (e) => { if (e.target === back) layer.close(); });
  under.inert = true;
  document.body.append(back);
  document.documentElement.classList.add("layered");
  layers.push(layer);
  back.querySelector(focusOn).focus();
  return layer.close;
}
document.addEventListener("keydown", (e) => { if (e.key === "Escape") layers.at(-1)?.close(); });
export const closeLayers = () => { while (layers.length) layers.at(-1).close(); };

export function drawer(title, content, sub) {
  const id = newId("title");
  let close = () => {};
  const back = h("div", { class: "drawer-back" },
    h("div", { class: "drawer", role: "dialog", "aria-modal": "true", "aria-labelledby": id },
      h("header", {}, h("div", {}, h("h2", { id }, title), sub && h("div", { class: "muted small" }, sub)), h("button", { class: "close", onClick: () => close() }, "Close")),
      h("div", { class: "content" }, content)));
  close = openLayer(back, ".close");
  return { close, body: back.querySelector(".content") };
}

/** Ask before something that cannot be taken back. Resolves to true only when the person presses the named action. */
export function confirmAction(title, text, verb) {
  return new Promise((resolve) => {
    const head = newId("title"), body = newId("text");
    let close = () => {}, agreed = false;
    const back = h("div", { class: "drawer-back center" }, h("div", { class: "confirm", role: "alertdialog", "aria-modal": "true", "aria-labelledby": head, "aria-describedby": body },
      h("h2", { id: head }, title), h("p", { id: body }, text),
      h("div", { class: "row" }, h("button", { class: "cancel", onClick: () => close() }, "Cancel"), h("button", { class: "danger", onClick: () => { agreed = true; close(); } }, verb))));
    close = openLayer(back, ".cancel", () => resolve(agreed));
  });
}

/** Live log for a background job. Polls until the job ends, then calls onDone(job). */
export function jobLog(jobId, onDone, onLine) {
  const box = h("div", { class: "log", "aria-live": "polite" }, "starting...\n");
  let seen = 0, stopped = false;
  async function tick() {
    if (stopped || !box.isConnected && seen > 0) return;
    try {
      const job = await api.get(`/jobs/${jobId}?since=${seen}`);
      if (seen === 0 && job.log.length) box.textContent = "";
      for (const line of job.log) { box.append(h("span", { class: line.level }, `${fmt.time(line.ts_utc)}  ${line.message}\n`)); onLine?.(line); }
      seen = job.log_total;
      box.scrollTop = box.scrollHeight;
      if (job.status !== "running") { stopped = true; if (job.error) box.append(h("span", { class: "error" }, `FAILED: ${job.error}\n`)); onDone?.(job); return; }
    } catch (e) { box.append(h("span", { class: "error" }, `${e.message}\n`)); stopped = true; return; }
    setTimeout(tick, 700);
  }
  setTimeout(tick, 300);
  return box;
}

// ---------------------------------------------------------------- tooltip
const tip = () => document.getElementById("tooltip");
/** Show `content` while the pointer is on `el`, or while it has the keyboard focus (give it a tabindex for that). Escape hides it. */
export function hover(el, content) {
  const place = (x, y) => {
    const t = tip();
    mount(t, typeof content === "function" ? content() : content);
    t.hidden = false;
    t.style.left = `${Math.max(8, Math.min(x + 14, innerWidth - t.offsetWidth - 8))}px`;
    t.style.top = `${y + 14 + t.offsetHeight > innerHeight ? Math.max(8, y - t.offsetHeight - 10) : y + 14}px`;      // above the pointer when there is no room below
  };
  const hide = () => { tip().hidden = true; };
  el.addEventListener("mousemove", (e) => place(e.clientX, e.clientY));
  el.addEventListener("mouseleave", hide);
  el.addEventListener("focus", () => { if (el.matches(":focus-visible")) { const r = el.getBoundingClientRect(); place(r.left, r.bottom - 6); } });
  el.addEventListener("blur", hide);
  el.addEventListener("keydown", (e) => { if (e.key === "Escape" && !tip().hidden) { e.stopPropagation(); hide(); } });
  return el;
}
