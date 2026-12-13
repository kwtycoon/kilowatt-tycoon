// Live protocol monitor for the WebAssembly game. This code only observes
// the simulation. Pausing the display never pauses a charging visit.
import {
  Feed, protocols, inspect, summarize, parseMessage, filterRows, portColumns, csv, fmt, money,
  latestRows, latestCells, transactionId, relatedVisit, visitCheck,
} from "./protocol_model.js";
import { renderReport } from "./kwwhat_report.js";

const icons = {
  terminal: "m5 6 6 6-6 6 M13 18h6",
  activity: "M2 12h5l3-9 4 18 3-9h5",
  ocpp: "M8 3v5m8-5v5M5 8h14v3a7 7 0 0 1-14 0ZM12 18v3",
  openadr: "M14 2 4 14h7l-1 8 10-12h-7Z",
  ocpi: "M9 5h6a4 4 0 0 1 0 8H9a3 3 0 0 0 0 6h7M7 5a2 2 0 1 1-4 0 2 2 0 0 1 4 0 M21 19a2 2 0 1 1-4 0 2 2 0 0 1 4 0",
  close: "M6 6l12 12M18 6 6 18",
  expand: "M4 10V4h6m4 0h6v6m0 4v6h-6m-4 0H4v-6",
  collapse: "M10 4v6H4m16 0h-6V4M4 14h6v6m4 0v-6h6",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0Zm-2 5 6 6",
  pause: "M9 5v14m6-14v14", play: "M7 4v16l12-8Z",
  download: "M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4",
  copy: "M9 9h12v12H9zM5 15H3V3h12v2",
  left: "m14 6-6 6 6 6", right: "m10 6 6 6-6 6", down: "m6 9 6 6 6-6",
  chart: "M5 20V10m7 10V4m7 16v-7",
  arrow: "M4 12h16m-6-6 6 6-6 6",
  alert: "m12 3 10 18H2ZM12 10v4m0 3v.1",
  check: "M4 12l5 5L20 6",
};
function icon(key) {
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round"
    stroke-linejoin="round" stroke-width="1.9" aria-hidden="true"><path d="${icons[key]}"/></svg>`;
}
function btn(id, glyph, text, label = text) {
  return `<button type="button" data-do="${id}" title="${label}" aria-label="${label}">${icon(glyph)}${text}</button>`;
}
function el(tag, style, text) {
  const node = document.createElement(tag);
  if (style) node.className = style;
  if (text != null) node.textContent = text;
  return node;
}

const ids = Object.keys(protocols);
const pageSize = 80;
const launch = document.getElementById("game-launch");
const tab = el("button");
tab.id = "nerd-curtain-tab";
tab.type = "button";
tab.title = "Nerd curtain · F2";
tab.setAttribute("aria-controls", "protocol-feed");
tab.setAttribute("aria-label", "Open nerd curtain");
tab.setAttribute("aria-keyshortcuts", "F2");
tab.setAttribute("aria-expanded", "false");
tab.innerHTML = `${icon("terminal")}<span>Nerds</span><i></i>`;

const panel = el("section");
panel.id = "protocol-feed";
panel.hidden = true;
panel.setAttribute("aria-label", "Nerd curtain");
panel.tabIndex = -1;
// Only static labels and icons are interpolated here. All feed strings,
// including IDs, error messages and the JSON, are inserted as plain text.
panel.innerHTML = `
  <header class="pf-head">
    <strong>${icon("terminal")} Nerd curtain</strong>
    <kbd>F2</kbd>
    <button type="button" class="pf-live" data-do="live" aria-label="Pause live feed"></button>
    ${btn("expand", "expand", "", "Expand curtain")}
    ${btn("close", "close", "", "Close nerd curtain")}
  </header>
  <nav aria-label="Protocol" class="pf-tabs">${ids.map(id => `
    <button type="button" data-protocol="${id}" aria-label="${protocols[id].title}">
      ${icon(id)}${protocols[id].title}<small>${protocols[id].version}</small>
    </button>`).join("")}
  </nav>
  <div class="pf-body">
    <div class="pf-main">
      <div class="pf-overview">
        <div class="pf-stats" aria-label="Live measurements"></div>
        <button type="button" class="pf-plot" disabled>
          <span class="pf-drawing"></span>
          <span class="pf-axis"></span>
          <span class="pf-cursor" hidden><span></span></span>
        </button>
      </div>
      <div class="pf-views" role="group" aria-label="Event view">
        <button type="button" data-do="messages">Messages</button>
        <button type="button" data-do="latest"></button>
        <span></span>
      </div>
      <div class="pf-controls">
        <label class="pf-search">${icon("search")}<input type="search" autocomplete="off" spellcheck="false"
          aria-label="Search messages" placeholder="Search messages"></label>
        <select class="pf-group" aria-label="Message type"></select>
        <select class="pf-scope" aria-label="Source"></select>
      </div>
      <div class="pf-trace" hidden></div>
      <div class="pf-columns"><span></span><span></span><span></span><span></span></div>
      <div class="pf-events" role="region" aria-label="Messages"></div>
      <footer>
        <span class="pf-counter"></span>
        <div class="pf-pages">
          ${btn("newer", "left", "", "Newer messages")}
          ${btn("older", "right", "", "Older messages")}
        </div>
        ${btn("analyze", "chart", "kwwhat", "Analyze OCPP reliability with kwwhat")}
        ${btn("export", "download", "Export")}
        <div class="pf-export" hidden>
          <strong>Export</strong>
          <button type="button" data-do="csv">All messages · CSV</button>
          <button type="button" data-do="matching">Matching messages · CSV</button>
          <button type="button" data-do="jsonl">Matching messages · JSONL</button>
          <button type="button" data-do="ports">Port registry · CSV</button>
          <button type="button" data-do="bundle">kwwhat inputs · ZIP</button>
        </div>
      </footer>
    </div>
    <aside class="pf-side" hidden>
      <div class="pf-detail-head">
        <strong></strong>
        ${btn("report", "chart", "kwwhat", "Return to kwwhat overview")}
        ${btn("inputs", "download", "Inputs · ZIP", "Export all kwwhat inputs")}
        ${btn("prev", "left", "", "Previous message")}
        ${btn("next", "right", "", "Next message")}
        ${btn("back", "close", "", "Close details")}
      </div>
      <div class="pf-detail"></div>
    </aside>
  </div>
  <div class="pf-notice" role="status" hidden></div>`;
document.body.append(tab, panel);

const $ = selector => panel.querySelector(selector);
const action = name => $(`[data-do="${name}"]`);
const stream = $(".pf-events");
const detail = $(".pf-detail");
const groupPick = $(".pf-group");
const scopePick = $(".pf-scope");
const searchBox = $(".pf-search input");
const makeMap = initialize => Object.fromEntries(ids.map(id => [id, initialize(id)]));
const makeFilter = id => ({ scope: "", group: "", search: "", latest: false, chart: id === "openadr" ? 0 : 1 });
let logs = makeMap(id => new Feed(id));
let filters = makeMap(makeFilter);
let kind = "ocpp";
let currentPorts = [];
let held = null;
let page = 0;
let matches = [];
let selected = null;
let wide = false;
let analysis = null;
let dirty = true;
let noticeTimer;

function notice(message) {
  const box = $(".pf-notice");
  box.textContent = message;
  box.hidden = false;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { box.hidden = true; }, 2300);
}

const rows = (id = kind) => held ? held.rows[id] : logs[id].records;
const ports = () => held ? held.ports : currentPorts;
const count = () => ids.reduce((sum, id) => sum + logs[id].received, 0);
const position = () => matches.indexOf(selected);

function liveButton() {
  const pending = held ? count() - held.count : 0;
  const label = held ? "Resume live feed" : "Pause live feed";
  const key = held ? "Resume" + (pending > 0 ? " · " + fmt(pending) : "") : "Live";
  const control = action("live");
  if (control.dataset.value === key) return;
  control.dataset.value = key;
  control.title = label + " · The game keeps running";
  control.setAttribute("aria-label", label);
  control.innerHTML = held ? icon("play") : '<i></i>' + icon("pause");
  control.append(key);
  panel.classList.toggle("pf-held", !!held);
}

function hold() {
  if (held) return;
  held = { rows: makeMap(id => logs[id].records.slice()), ports: currentPorts, count: count() };
  liveButton();
}

function resetView() {
  page = 0;
  stream.scrollTop = 0;
  selected = analysis = null;
  $(".pf-export").hidden = true;
  render();
}

function toggle(show) {
  panel.hidden = !show;
  tab.setAttribute("aria-expanded", String(show));
  tab.setAttribute("aria-label", show ? "Close nerd curtain" : "Open nerd curtain");
  if (show) {
    render();
    panel.focus({ preventScroll: true });
  } else {
    selected = analysis = held = null;
    page = 0;
    stream.scrollTop = 0;
    $(".pf-export").hidden = true;
    document.querySelector("body.game-mode > canvas")?.focus({ preventScroll: true });
  }
}

function changeTab(id, filter) {
  kind = id;
  if (filter) filters[kind] = { ...makeFilter(kind), ...filter };
  searchBox.value = filters[kind].search;
  resetView();
}

function options(picker, label, values, chosen) {
  const ordered = Array.from(new Set(values.filter(Boolean))).sort();
  if (chosen && !ordered.includes(chosen)) ordered.push(chosen);
  const key = JSON.stringify([label, ...ordered]);
  if (picker.dataset.key !== key) {
    picker.replaceChildren(new Option(label, ""), ...ordered.map(s => new Option(s, s)));
    picker.dataset.key = key;
  }
  picker.value = chosen;
  picker.classList.toggle("pf-filtered", !!chosen);
}

function controls(data, f) {
  panel.classList.toggle("pf-latest", f.latest);
  action("messages").setAttribute("aria-pressed", String(!f.latest));
  action("latest").setAttribute("aria-pressed", String(f.latest));
  action("latest").textContent = protocols[kind].view;
  $(".pf-views span").textContent = fmt(data.length) + (data.length === 1 ? " message" : " messages");
  const headings = f.latest ? protocols[kind].headings : ["UTC", "Message", "Source", "Reading"];
  const columns = $(".pf-columns");
  headings.forEach((heading, i) => { columns.children[i].textContent = heading; });
  const groups = new Set(), sources = new Set();
  let issues = false;
  for (const r of data) {
    if (r.request) continue;
    groups.add(r.group);
    sources.add(kind === "openadr" ? r.site : r.charger);
    if (r.issue || r.reply?.issue) issues = true;
  }
  if (issues) groups.add("Issues");
  if (kind === "ocpp") for (const p of ports()) sources.add(p.charge_point_id);
  options(groupPick, "All types", [...groups], f.group);
  options(scopePick, protocols[kind].scope, [...sources], f.scope);
  scopePick.setAttribute("aria-label", protocols[kind].label);
  const trace = $(".pf-trace");
  trace.hidden = !f.session && f.transaction == null && !f.signal && !f.period;
  if (!trace.hidden) {
    const clear = el("button", "", "Clear trace");
    clear.dataset.do = "clear";
    const title = f.period ? (kind === "ocpp" ? "Visit" : "Grid during " + f.period.id) + " · " + f.scope :
      f.signal ? f.signal + " · " + f.origin :
      f.session ? "Session · " + f.session : "Transaction · " + f.transaction;
    trace.replaceChildren(el("span", "", title), clear);
  }
}

let plot = [];
let plotMetric;
let peakPoint;
function prettyValue(metric, n) {
  if (metric.currency) return money(n, metric.currency, metric.digits) + (metric.unit || "");
  return fmt(n, 2) + (metric.unit ? " " + metric.unit : "");
}
function drawPlot(metric) {
  const target = $(".pf-plot");
  const drawing = $(".pf-drawing");
  const axis = $(".pf-axis");
  plotMetric = metric;
  plot = metric.series || [];
  peakPoint = plot[0];
  target.disabled = !plot.some(p => p.seq);
  target.title = target.disabled ? "" : plot.length === 1 ? "Open source message" :
    "Select a point to inspect its source message. Select Peak or press Enter to open the highest reading.";
  $(".pf-cursor").hidden = true;
  axis.replaceChildren();
  drawing.replaceChildren();
  if (plot.length < 2) {
    const text = plot.length ? prettyValue(metric, plot[0].value) + " at " + plot[0].time + " UTC" : "No readings yet";
    drawing.append(el("span", "pf-wait", text));
    target.setAttribute("aria-label", (target.disabled ? "" : "Open reading · ") + metric.label + " · " + text);
    return;
  }
  let high = -Infinity, low = 0;
  for (const point of plot) {
    if (point.value > high) peakPoint = point;
    high = Math.max(high, point.value);
    low = Math.min(low, point.value);
  }
  const first = plot[0].ms;
  const duration = plot.at(-1).ms - first;
  const byTime = duration > 0 && Number.isFinite(duration);
  // Retain both extrema per pixel bucket, so a brief spike is visible
  // even after hours of meter readings. Coordinates are numeric only.
  const buckets = new Map();
  for (const [i, point] of plot.entries()) {
    const relative = byTime ? (point.ms - first) / duration : i / (plot.length - 1);
    point.x = Math.min(1, Math.max(0, Number.isFinite(relative) ? relative : 0));
    const x = Math.floor(point.x * 420);
    const group = buckets.get(x);
    if (!group) buckets.set(x, { min: i, max: i });
    else if (point.value < plot[group.min].value) group.min = i;
    else if (point.value > plot[group.max].value) group.max = i;
  }
  const points = new Set([0, plot.length - 1]);
  for (const { min, max } of buckets.values()) { points.add(min); points.add(max); }
  const xy = [...points].sort((a, b) => a - b).map(i => {
    const p = plot[i], y = 58 - 53 * (p.value - low) / (Math.max(0, high) - low || 1);
    return [(p.x * 500).toFixed(1), y.toFixed(1)];
  });
  const path = xy.map(([x, y], i) => {
    if (!i) return "M" + x + " " + y;
    return metric.step ? "H" + x + "V" + y : "L" + x + " " + y;
  }).join("");
  drawing.innerHTML = `<svg viewBox="0 0 500 62" preserveAspectRatio="none" aria-hidden="true">
    <defs><linearGradient id="pf-area" x1="0" x2="0" y1="0" y2="1">
      <stop offset="0" stop-color="currentColor" stop-opacity=".31"/>
      <stop offset="1" stop-color="currentColor" stop-opacity=".015"/>
    </linearGradient></defs>
    <path d="${path}L500 62H0Z" fill="url(#pf-area)"/>
    <path d="${path}" stroke="currentColor" vector-effect="non-scaling-stroke" stroke-width="1.8" fill="none"/>
  </svg>`;
  const peak = "Peak " + prettyValue(metric, high);
  const days = Math.floor(plot.at(-1).ms / 86400000) - Math.floor(first / 86400000);
  const end = plot.at(-1).time + (days > 0 ? " +" + days + "d" : "");
  axis.append(el("span", "", plot[0].time), el("span", "pf-peak", peak), el("span", "", end));
  target.setAttribute("aria-label", `${metric.label}, ${plot[0].time} to ${end} UTC. ${peak}. Open peak message`);
}

function chartPoint(e) {
  if (plot.length < 2 || e.target.closest(".pf-peak")) return peakPoint;
  const box = e.currentTarget.getBoundingClientRect();
  const x = (e.clientX - box.left) / box.width;
  return plotMetric.step ? plot.findLast(point => point.x <= x) || plot[0] :
    plot.reduce((a, b) => Math.abs(b.x - x) < Math.abs(a.x - x) ? b : a);
}

$(".pf-plot").addEventListener("pointermove", e => {
  if (plot.length < 2) return;
  const p = chartPoint(e);
  const cursor = $(".pf-cursor");
  cursor.style.left = 100 * p.x + "%";
  cursor.classList.toggle("pf-flip", p.x > .55);
  cursor.firstElementChild.textContent = p.time + " · " + prettyValue(plotMetric, p.value);
  cursor.hidden = false;
});
$(".pf-plot").addEventListener("pointerleave", () => { $(".pf-cursor").hidden = true; });
$(".pf-plot").addEventListener("click", e => {
  const point = e.detail === 0 ? peakPoint : chartPoint(e);
  if (!point?.seq) return notice("This change comes from the port registry.");
  const source = r => r.seq === point.seq;
  if (!rows().some(source)) return notice("That reading has left the history.");
  hold();
  // A snapshot, search or message-type filter can hide the original
  // sample. Keep the device, visit and time range when revealing it.
  if (!matches.some(source)) changeTab(kind, { ...filters[kind], latest: false, group: "", search: "" });
  moveTo(matches.find(source));
});

function overview(data, filter) {
  const { stats } = summarize(kind, data, ports(), filter);
  if (!stats[filter.chart]) filter.chart = 0;
  const cards = $(".pf-stats");
  if (cards.childElementCount !== stats.length) {
    cards.replaceChildren(...stats.map(() => {
      const card = el("button");
      card.append(el("span"), el("strong"), el("small"));
      return card;
    }));
  }
  stats.forEach((m, i) => {
    const card = cards.children[i];
    const active = i === filter.chart;
    card.dataset.chart = i;
    card.title = "Plot " + m.label.toLowerCase() + (m.unit ? " (" + m.unit + ")" : "");
    card.classList.toggle("pf-warn", !!m.alert);
    card.setAttribute("aria-pressed", String(active));
    card.children[0].textContent = m.label;
    card.children[1].textContent = m.value;
    card.children[2].textContent = m.unit ?? "";
  });
  drawPlot(stats[filter.chart]);
}

function messageButton(row) {
  const button = el("button", "pf-row");
  button.dataset.seq = row.seq;
  button.setAttribute("aria-pressed", String(selected === row));
  const warning = row.issue || row.reply?.issue;
  const latest = filters[kind].latest;
  const [key, name, origin, note] = latest ? latestCells(row) :
    [row.time, row.action, row.source, row.note || row.reply?.note];
  const title = el("span", "pf-action", name);
  const source = el("span", "pf-source", origin || "—");
  const value = el("span", "pf-value", note || "—");
  const tone = warning ? "issue" : /Telemetry|MeterValues|PATCH|Heartbeat/.test(row.action)
    ? "reading" : /Boot|Start|Register|Session PUT|Price/.test(row.action)
      ? "start" : /Stop|CDR/.test(row.action) ? "end" : "other";
  button.dataset.tone = tone;
  if (!latest && row.reply) {
    const pair = el("small", "pf-pair", "↔");
    pair.title = "Paired response";
    title.append(pair);
  }
  button.title = [row.entry.timestamp, row.action, row.source, row.note, row.reply?.note].filter(Boolean).join(" · ");
  button.append(el("span", "pf-key", key), title, source, value);
  return button;
}

function showMessages(data) {
  const start = page * pageSize;
  const visible = matches.slice(start, start + pageSize);
  const focused = stream.contains(document.activeElement) && document.activeElement.dataset.seq;
  if (visible.length) {
    stream.replaceChildren(...visible.map(messageButton));
    if (focused) stream.querySelector(`[data-seq="${focused}"]`)?.focus({ preventScroll: true });
  } else {
    const blank = el("div", "pf-empty");
    const clear = el("button", "", "Clear filters");
    clear.dataset.do = "clear";
    const name = filters[kind].latest ? protocols[kind].view.toLowerCase() : "messages";
    blank.append(el("strong", "", data.length ? "No matching " + name : "Listening for " + protocols[kind].title));
    blank.append(data.length ? clear : el("p", "", protocols[kind].hint));
    stream.replaceChildren(blank);
  }
  const end = Math.min(matches.length, start + pageSize);
  const count = $(".pf-counter");
  const paginated = matches.length > pageSize;
  const unit = filters[kind].latest ? protocols[kind].view.toLowerCase() : "events";
  count.textContent = paginated
    ? `${fmt(start + 1)}–${fmt(end)} of ${fmt(matches.length)}`
    : fmt(matches.length) + " " + (matches.length === 1 ? unit.slice(0, -1) : unit);
  count.title = `${fmt(data.length)} raw messages retained. Newest first. Matched OCPP replies share a row.`;
  $(".pf-pages").hidden = !paginated;
  action("newer").disabled = !page;
  action("older").disabled = end >= matches.length;
  action("analyze").hidden = kind !== "ocpp";
  action("analyze").disabled = !data.length || analyzing || packing;
  action("ports").hidden = kind !== "ocpp";
  action("ports").disabled = !ports().length;
  action("bundle").hidden = kind !== "ocpp";
  action("bundle").disabled = !data.length || packing || analyzing;
  action("export").disabled = !data.length && !(kind === "ocpp" && ports().length);
  action("csv").disabled = !data.length;
  action("matching").disabled = action("jsonl").disabled = !matches.length;
}

function facts(parent, fields) {
  const dl = el("dl");
  for (const [name, value] of fields) dl.append(el("dt", "", name), el("dd", "", value));
  parent.append(dl);
}

function payload(parent, title, row, open = true) {
  const block = el("details", "pf-wire");
  block.open = open;
  const summary = el("summary", "", title);
  const copy = el("button");
  copy.innerHTML = icon("copy") + "Copy";
  copy.setAttribute("aria-label", "Copy " + title.toLowerCase());
  copy.addEventListener("click", e => {
    e.preventDefault();
    copyRaw(row.entry.msg);
  });
  summary.append(copy);
  const obj = parseMessage(row.entry);
  const code = el("pre", "", typeof obj === "string" ? obj : JSON.stringify(obj, null, 2));
  code.tabIndex = 0;
  block.append(summary, code);
  parent.append(block);
}

function visitPanel(check) {
  const box = el("div", "pf-check");
  const mismatch = check.difference && !check.rounding;
  const label = el("strong", mismatch ? "pf-mismatch" : "");
  label.innerHTML = icon(mismatch ? "alert" : "check");
  label.append(mismatch
    ? "Meter and receipt differ by " + fmt(Math.abs(check.difference)) + " Wh"
    : check.rounding ? "Meter and receipt agree within OCPP rounding" : "Meter and receipt agree");
  box.append(label);
  const line = (key, value, action) => {
    const item = el(action ? "button" : "div", "pf-check-line");
    const name = el("span", "pf-" + key);
    name.innerHTML = icon(key);
    name.append(protocols[key].title);
    item.append(name, value);
    if (action) {
      item.insertAdjacentHTML("beforeend", icon("arrow"));
      item.addEventListener("click", action);
    }
    box.append(item);
  };
  const reason = { Local: "Local stop", PowerLoss: "Power loss" }[check.reason] || check.reason;
  line("ocpp", check.metered + (reason ? " · " + reason : ""));
  line("ocpi", check.reported + " · " + check.billed);
  if (check.grid) {
    const label = check.grid.signal === "Report" ? " highest reported average" : " site peak during visit";
    line("openadr", check.peak + label, () => changeTab("openadr", check.grid));
  }
  detail.append(box);
}

function inspectMessage(row) {
  const meta = inspect(row, ports(), rows("ocpi"));
  const head = el("div", "pf-intro");
  const tag = el("span", "pf-tag", row.group);
  head.append(tag, el("time", "", String(row.entry.timestamp).slice(0, 10) + " · " + row.time + " UTC"));
  detail.append(head, el("h3", "", row.action));
  if (meta.text) detail.append(el("p", "", meta.text));

  const links = el("div", "pf-links");
  function link(label, trigger) {
    const b = el("button", "", label);
    b.addEventListener("click", trigger);
    links.append(b);
  }
  const related = relatedVisit(row, rows("ocpp"), rows("ocpi"));
  const check = visitCheck(row, related, rows("ocpp"), rows("ocpi"), rows("openadr"));
  if (check) visitPanel(check);
  const session = row.session ?? related?.session;
  const transaction = transactionId(kind === "ocpp" ? row : related);
  if (session && !filters[kind].session) {
    link("Trace " + session, () => changeTab("ocpi", { session }));
  }
  if (transaction != null && filters[kind].transaction == null) {
    link("OCPP · Txn " + transaction, () => changeTab("ocpp", { scope: row.charger, transaction }));
  }
  if (row.charger) {
    if (kind !== "ocpp" || filters[kind].latest || filters[kind].transaction != null) {
      link("OCPP · " + row.charger, () => changeTab("ocpp", { scope: row.charger }));
    }
    if (kind !== "ocpi" || filters[kind].session) {
      link("OCPI · " + row.charger, () => changeTab("ocpi", { scope: row.charger }));
    }
  }
  if (meta.site && kind !== "openadr") {
    link("OpenADR · " + meta.site, () => changeTab("openadr", { scope: meta.site, latest: true }));
  }
  if (kind === "openadr" && !filters.openadr.signal && ["Event", "Report"].includes(row.group)) {
    link("Signal history", () => changeTab("openadr", {
      scope: row.site || "", signal: row.action, origin: row.source,
    }));
  }
  if ((kind === "openadr" || row.group === "Incident") && row.site && ports().length) {
    const targets = new Set(ports().filter(p => p.location_id === row.site).map(p => p.charge_point_id));
    for (const id of targets) link("OCPP · " + id, () => changeTab("ocpp", { scope: id }));
  }
  if (links.childElementCount) detail.append(links);
  facts(detail, meta.fields);
  payload(detail, row.reply ? "Request" : "Payload", row);
  if (row.reply) payload(detail, row.reply.type === 4 ? "Call error" : "Response", row.reply);
  if (meta.tariff) payload(detail, "Published tariff", meta.tariff, false);
}

function showSide() {
  const show = !!(analysis || selected || wide);
  $(".pf-side").hidden = !show;
  panel.classList.toggle("pf-split", show);
  panel.classList.toggle("pf-report", !!analysis);
  action("expand").innerHTML = icon(show ? "collapse" : "expand");
  action("expand").title = show ? "Collapse curtain" : "Expand curtain";
  action("expand").setAttribute("aria-label", action("expand").title);
  const preview = wide && !selected && !analysis;
  $(".pf-detail-head strong").textContent = analysis ? "kwwhat · Charging overview" : preview ? "Latest message" : "Message details";
  action("report").hidden = !!analysis || !held?.report;
  action("inputs").hidden = !analysis?.ok;
  action("inputs").disabled = packing;
  action("prev").hidden = action("next").hidden = !selected;
  action("prev").disabled = position() <= 0;
  action("next").disabled = position() >= matches.length - 1;
  detail.replaceChildren();
  if (!show) return;
  if (analysis) renderAnalysis();
  else if (selected || matches.length) inspectMessage(selected || matches[0]);
  else detail.append(el("p", "", "Select a message to see its decoded fields and original payload."));
  detail.scrollTop = analysis?.scroll || 0;
}

function render() {
  if (panel.hidden) return;
  const filter = filters[kind];
  const data = rows();
  panel.dataset.active = kind;
  for (const b of panel.querySelectorAll("[data-protocol]")) {
    b.setAttribute("aria-pressed", String(b.dataset.protocol === kind));
  }
  liveButton();
  controls(data, filter);
  overview(data, filter);
  const filtered = filterRows(data, filter);
  matches = filter.latest ? latestRows(kind, filtered, ports()) : filtered.reverse();
  showMessages(data);
  showSide();
  dirty = false;
}

function moveTo(row) {
  if (!row) return;
  hold();
  analysis = null;
  selected = row;
  const i = position();
  page = Math.floor(i / pageSize);
  showMessages(rows());
  showSide();
  stream.children[i % pageSize]?.scrollIntoView({ block: "nearest" });
  action("back").focus({ preventScroll: true });
}

function back() {
  wide = false;
  analysis = selected = null;
  showMessages(rows());
  showSide();
  panel.focus({ preventScroll: true });
}

async function copyRaw(text) {
  try {
    await navigator.clipboard.writeText(text);
    notice("Payload copied");
  } catch {
    const area = el("textarea");
    area.value = text;
    panel.append(area);
    area.select();
    const copied = document.execCommand?.("copy");
    area.remove();
    notice(copied ? "Payload copied" : "Clipboard unavailable. Select the payload to copy it.");
  }
}

function download(type) {
  const ext = type === "jsonl" ? "jsonl" : "csv";
  const registry = type === "ports";
  const matching = type === "matching" || type === "jsonl";
  const selected = new Set(matches);
  const data = registry ? ports() : rows()
    .filter(row => !matching || selected.has(row.request || row)).map(row => row.entry);
  const text = type === "jsonl" ? data.map(r => JSON.stringify(r)).join("\n") :
    csv(registry ? portColumns : protocols[kind].columns, data);
  const blob = new Blob([text], { type: ext === "csv" ? "text/csv;charset=utf-8" : "application/x-ndjson" });
  save(blob, registry ? "ocpp_ports.csv" : kind + (matching ? "_filtered." : "_messages.") + ext);
  notice("Exported " + fmt(data.length) + (registry ? " ports" : " messages"));
}

function save(blob, filename) {
  const link = el("a");
  link.href = URL.createObjectURL(blob);
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 5000);
}

let packing = false;
async function exportInputs() {
  if (packing || analyzing) return;
  packing = action("bundle").disabled = action("inputs").disabled = true;
  action("analyze").disabled = true;
  notice("Preparing all OCPP messages and equipment files…");
  try {
    // Freeze the inputs at the click, even while the local module loads.
    const messages = rows("ocpp").map(r => r.entry);
    const registry = ports();
    const { exportOcpp } = await import("./kwwhat_analyze.js");
    const zip = await exportOcpp(messages, registry);
    save(zip, "kwwhat.zip");
    notice("Exported OCPP, chargers, ports and connectors");
  } catch {
    notice("Couldn’t build the ZIP. Check your connection or export the CSV files.");
  } finally {
    packing = action("inputs").disabled = false;
    action("analyze").disabled = action("bundle").disabled = !rows("ocpp").length;
  }
}

let analyzing = false;
async function analyze() {
  if (analyzing || packing || !rows("ocpp").length) return;
  hold();
  selected = null;
  if (held.report) {
    analysis = held.report;
    showSide();
    action("back").focus({ preventScroll: true });
    return;
  }
  const snapshot = held;
  analyzing = action("analyze").disabled = action("bundle").disabled = true;
  const task = analysis = { loading: true, view: { limit: 8 } };
  showSide();
  action("back").focus({ preventScroll: true });
  try {
    const { analyzeOcpp } = await import("./kwwhat_analyze.js");
    const result = await analyzeOcpp(snapshot.rows.ocpp.map(r => r.entry), snapshot.ports);
    Object.assign(task, result);
    if (task.ok) snapshot.report = task;
  } catch (error) {
    task.error = error.message;
  } finally {
    analyzing = task.loading = false;
    action("analyze").disabled = action("bundle").disabled = !rows("ocpp").length;
    if (analysis === task) showSide();
  }
}

function renderAnalysis() {
  if (analysis.loading) {
    detail.append(el("p", "kw-loading", "Analyzing all retained OCPP messages on this device. The first run downloads DuckDB-Wasm."));
    return;
  }
  if (!analysis.ok) {
    const retry = el("button", "kw-more", "Try again");
    retry.onclick = analyze;
    detail.append(el("p", "", "Couldn’t run DuckDB. Check your connection or export the CSV files."),
      el("pre", "", analysis.error), retry);
    return;
  }
  const locations = new Map();
  for (const r of rows("ocpi")) {
    if (r.action === "Location PUT" && r.site) locations.set(r.site, parseMessage(r.entry)?.name);
  }
  const open = (charger, filter = {}) => {
    analysis.scroll = detail.scrollTop;
    changeTab("ocpp", { scope: charger, ...filter });
    if (!matches.length) notice("No matching messages remain in the log.");
  };
  renderReport(detail, analysis.metrics, analysis.view, {
    el, icon, locations,
    openVisit(v) {
      // A preparing attempt can fail before it has a transaction ID.
      const filter = v.txn == null ? { period: { start: v.start_ms, end: v.end_ms ?? Infinity } }
        : { transaction: Number(v.txn) };
      open(v.charger, filter);
      moveTo(matches.find(r => r.action === "StopTransaction") || matches[0]);
    },
    openOutage({ charger, type, start }) {
      open(charger);
      const fault = type === "FAULTED" && matches.find(r => r.ms === start && r.status === "Faulted");
      moveTo(fault || matches.find(r => r.ms <= start) || matches.at(-1));
    },
    openPort(charger) {
      open(charger);
      moveTo(matches.find(r => r.action === "StatusNotification") || matches[0]);
    },
  });
}

tab.addEventListener("click", () => toggle(panel.hidden));
groupPick.addEventListener("change", () => { filters[kind].group = groupPick.value; resetView(); });
scopePick.addEventListener("change", () => {
  Object.assign(filters[kind], { scope: scopePick.value, transaction: null, session: null, signal: null, period: null });
  resetView();
});
searchBox.addEventListener("input", () => { filters[kind].search = searchBox.value; resetView(); });
stream.addEventListener("pointerdown", event => { if (event.target.closest(".pf-row")) hold(); });
stream.addEventListener("scroll", () => {
  if (!panel.hidden && stream.scrollTop > 12) hold();
});

panel.addEventListener("click", event => {
  const b = event.target.closest("button");
  if (!b || b.disabled) return;
  const d = b.dataset;
  if (d.do !== "export") $(".pf-export").hidden = true;
  if (d.protocol) return changeTab(d.protocol);
  if (d.seq) return moveTo(matches.find(row => row.seq === Number(d.seq)));
  if (d.chart) {
    filters[kind].chart = Number(d.chart);
    overview(rows(), filters[kind]);
  }
  switch (d.do) {
    case "messages":
    case "latest":
      filters[kind].latest = d.do === "latest";
      resetView();
      break;
    case "live":
      if (!held) hold();
      else { held = null; resetView(); }
      break;
    case "close": toggle(false); break;
    case "expand":
      if (wide || selected || analysis) back();
      else { wide = true; showSide(); }
      break;
    case "back": back(); break;
    case "prev": moveTo(matches[position() - 1]); break;
    case "next": moveTo(matches[position() + 1]); break;
    case "older":
    case "newer":
      hold();
      page += d.do === "older" ? 1 : -1;
      stream.scrollTop = 0;
      back();
      break;
    case "clear":
      filters[kind] = makeFilter(kind);
      changeTab(kind);
      break;
    case "analyze": analyze(); break;
    case "report": changeTab("ocpp"); analyze(); break;
    case "inputs":
    case "bundle": exportInputs(); break;
    case "export": $(".pf-export").hidden = !$(".pf-export").hidden; break;
    case "csv":
    case "matching":
    case "jsonl":
    case "ports": download(d.do); break;
  }
});

document.addEventListener("pointerdown", e => {
  if (!e.target.closest(".pf-export, [data-do='export']")) $(".pf-export").hidden = true;
});

// Winit listens on the game canvas. Capture shortcuts before they reach the
// game, but leave ordinary typing and camera controls outside the panel alone.
window.addEventListener("keydown", e => {
  if (tab.hidden || !document.body.classList.contains("game-mode") || e.ctrlKey || e.metaKey || e.altKey) return;
  if (e.key === "F2") {
    if (!e.repeat) toggle(panel.hidden);
  } else if (panel.hidden) {
    return;
  } else if (e.key === "Escape") {
    if (!$(".pf-export").hidden) $(".pf-export").hidden = true;
    else if (selected || analysis) back();
    else if (e.target === searchBox && searchBox.value) {
      searchBox.value = filters[kind].search = "";
      resetView();
    } else toggle(false);
  } else if (e.target.matches?.("input, select, textarea")) {
    return;
  } else if (e.key === "/") {
    searchBox.focus();
  } else if (selected && ["ArrowLeft", "ArrowRight"].includes(e.key)) {
    moveTo(matches[position() + (e.key === "ArrowLeft" ? -1 : 1)]);
  } else {
    return;
  }
  e.preventDefault();
  e.stopPropagation();
}, true);

// Drain each batch on the next paint even with the curtain closed. Rebuild
// only the active view, at most four times per second. Never touch the ECS.
let lastRefresh = 0;
let lastState;
function poll(now) {
  requestAnimationFrame(poll);
  const { app_state: state, hud_hidden, elements } = window.__kwtycoon_bridge ?? {};
  const hidden = !!hud_hidden || launch?.hidden === false;
  if (tab.hidden !== hidden) tab.hidden = hidden;
  // Show charger opens the inspector on the right. Keep the technician
  // and hero actions readable and tappable even on short landscape screens.
  tab.classList.toggle("pf-left", !!elements?.["Button_Close inspector"]?.width);
  if (state === "Loading" && lastState && lastState !== state) {
    logs = makeMap(id => new Feed(id));
    filters = makeMap(makeFilter);
    held = selected = analysis = null;
    searchBox.value = "";
    page = 0;
    dirty = true;
  }
  lastState = state;
  if (!panel.hidden && (hidden || !document.body.classList.contains("game-mode"))) toggle(false);
  for (const id of ids) {
    const key = "__kwtycoon_" + id + "_feed";
    const batch = window[key];
    if (!Array.isArray(batch) || !batch.length) continue;
    window[key] = null;
    logs[id].append(batch);
    if (kind === id) dirty = true;
  }
  if (Array.isArray(window.__kwtycoon_ocpp_ports) && currentPorts !== window.__kwtycoon_ocpp_ports) {
    currentPorts = window.__kwtycoon_ocpp_ports;
    dirty = true;
  }
  if (panel.hidden || now - lastRefresh < 250) return;
  lastRefresh = now;
  if (held) liveButton();
  else if (dirty) render();
}
requestAnimationFrame(poll);
