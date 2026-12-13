// A single held OCPP snapshot. Filter the small result tables in memory so
// inspecting a visit and returning to the same report never reruns DuckDB.
import { fmt } from "./protocol_model.js";

const outcomes = { first: "First try", retry: "After retries", failed: "Failed", active: "In progress" };
const percent = (n, total) => total > 0 ? fmt(100 * n / total) + "%" : "—";
const sum = (rows, key) => rows.reduce((s, row) => s + (row[key] ?? 0), 0);
const date = ms => ms == null ? "" : new Date(ms).toISOString().slice(0, 10);
const time = ms => new Date(ms).toISOString().slice(5, 16).replace("T", " ");
const count = (n, word) => fmt(n) + " " + word + (n === 1 ? "" : "s");

export function renderReport(root, metrics, view, { el, icon, locations, openVisit, openOutage, openPort }) {
  const { ports, visits, outages } = metrics;
  const sites = [...new Set(ports.map(p => p.site))].sort();
  const title = (name, text) => {
    const header = el("div", "kw-title");
    header.append(el("strong", "", name), el("span", "", text));
    return header;
  };
  const button = (className, label, click) => {
    const b = el("button", className, label);
    b.type = "button";
    b.addEventListener("click", click);
    return b;
  };
  const arrow = b => b.insertAdjacentHTML("beforeend", icon("right"));
  const picker = (label, options, key) => {
    const select = el("select");
    select.setAttribute("aria-label", label);
    for (const [value, name] of options) select.add(new Option(name, value));
    select.value = view[key] || "";
    select.onchange = () => {
      view[key] = select.value;
      if (key === "site") view.day = "";
      view.outcome = "";
      view.limit = 8;
      render();
      root.querySelector(`[aria-label="${label}"]`).focus({ preventScroll: true });
    };
    return select;
  };

  function render() {
    const inSite = row => !view.site || view.site === row.site;
    const equipment = ports.filter(inSite);
    const trips = visits.filter(inSite);
    const faults = outages.filter(inSite);
    const completed = trips.filter(v => v.outcome !== "active");
    const successful = completed.filter(v => v.outcome !== "failed").length;
    const minutes = sum(equipment, "minutes");
    const kwh = sum(completed, "kwh");
    const capacity = equipment.every(p => !p.minutes || p.kw > 0) ? sum(equipment, "capacity_kwh") : null;

    const top = el("div", "kw-top");
    if (sites.length > 1) {
      top.append(picker("Report site", [["", "All sites"], ...sites.map(s => [s, locations.get(s) || s])], "site"));
    } else {
      top.append(el("strong", "", locations.get(sites[0]) || sites[0] || "Network"));
    }
    top.append(el("span", "", count(equipment.length, "port")),
      el("time", "", time(metrics.firstMs) + " – " + time(metrics.lastMs) + " UTC"));

    const tiles = el("div", "kw-tiles");
    const metric = (name, value, caption) => {
      const tile = el("div");
      tile.append(el("span", "", name), el("strong", "", value), el("small", "", caption));
      tiles.append(tile);
    };
    metric("Visit success", percent(successful, completed.length), completed.length
      ? fmt(successful) + " of " + fmt(completed.length) + " completed" : "No completed visits");
    metric("Port uptime", percent(sum(equipment, "uptime"), minutes),
      minutes ? fmt(sum(equipment, "downtime")) + " min down" : "Waiting for runtime");
    metric("Energy delivered", fmt(kwh, 2) + " kWh", completed.length
      ? fmt(kwh / completed.length, 2) + " kWh per visit" : "Completed visits");
    metric("Capacity used", percent(kwh, capacity), capacity
      ? fmt(capacity, 1) + " kWh capacity" : "Needs ratings and runtime");

    const grid = el("div", "kw-grid");
    const history = el("div", "kw-visits");
    const health = el("div", "kw-health");
    visitList(history, trips);
    interruptions(health, faults);
    portHealth(health, equipment);
    grid.append(history, health);

    const notes = el("details", "kw-notes");
    notes.append(el("summary", "", "How kwwhat counts visits and uptime"),
      el("p", "", "A visit groups attempts at one site. The final attempt must deliver more than 0.1 kWh, stop normally and avoid a fault. Active visits stay out of success and energy totals. The date filter applies to the visit list by end date in UTC."),
      el("p", "", "Uptime divides available port minutes by commissioned port minutes. A gap longer than five minutes can count as offline. Gaps starting inside a fault count once. Capacity used divides completed energy by rated kW × commissioned hours, including downtime."),
      el("p", "", `Entire snapshot · ${fmt(metrics.messagesAnalyzed)} messages · ${fmt(metrics.transactions)} transactions · ${fmt(metrics.statusChanges)} status changes · ${fmt(metrics.attemptSuccess)} of ${fmt(metrics.attemptTotal)} completed attempts successful (${metrics.attemptSuccessRate}).`));
    if (metrics.revision) {
      const link = el("a", "", "kwwhat · " + metrics.revision.slice(0, 7) + " ↗");
      link.href = "https://github.com/appspace/kwwhat/commit/" + metrics.revision;
      link.target = "_blank";
      link.rel = "noreferrer";
      notes.append(link);
    }
    const scroll = root.scrollTop;
    root.replaceChildren(top, tiles, grid, notes);
    if (metrics.skipped) root.append(el("p", "", count(metrics.skipped, "invalid message") + " skipped."));
    root.scrollTop = scroll;
  }

  function visitList(parent, trips) {
    const days = [...new Set(trips.map(v => date(v.end_ms)).filter(Boolean))].sort().reverse();
    const entries = trips.filter(v => !view.day || date(v.end_ms) === view.day);
    const head = title("Visits", fmt(entries.length));
    if (days.length > 1) {
      head.append(picker("Visit end date", [["", "All dates"], ...days.map(d => [d, d])], "day"));
    }
    parent.append(head);
    if (!entries.length) {
      parent.append(el("p", "", "Open the station and start a charging session to see visits here."));
      return;
    }
    const bar = el("div", "kw-bar");
    const legend = el("div", "kw-legend");
    for (const [key, label] of Object.entries(outcomes)) {
      const n = entries.filter(v => v.outcome === key).length;
      if (!n && key === "active") continue;
      const swatch = el("span", "kw-" + key);
      swatch.style.flexGrow = n;
      swatch.title = label + " · " + percent(n, entries.length);
      bar.append(swatch);
      const filter = button("kw-" + key, label + " " + fmt(n), () => {
        view.outcome = view.outcome === key ? "" : key;
        view.limit = 8;
        render();
        root.querySelector(".kw-legend .kw-" + key).focus({ preventScroll: true });
      });
      filter.setAttribute("aria-pressed", String(view.outcome === key));
      filter.disabled = !n;
      legend.append(filter);
    }
    parent.append(bar, legend);
    const shown = entries.filter(v => !view.outcome || v.outcome === view.outcome);
    const average = sum(entries, "attempts") / entries.length;
    const summary = fmt(average, 2) + (average === 1 ? " attempt" : " attempts") + " per visit";
    parent.append(el("div", "kw-summary", count(shown.length, "visit") + " · " + summary));
    for (const v of shown.slice(0, view.limit)) {
      const row = button("kw-visit", null, () => openVisit(v));
      const id = el("span", "", v.charger);
      id.append(el("time", "", time(v.start_ms)));
      const status = el("span", "kw-" + v.outcome, outcomes[v.outcome]);
      const reason = v.outcome === "failed" && v.reason;
      status.append(el("small", "", reason || (v.txn ? "Txn " + v.txn : count(v.attempts, "attempt"))));
      const energy = el("span", "", v.outcome === "active" ? "—" : fmt(v.kwh, 2) + " kWh");
      if (v.end_ms != null) energy.append(el("small", "", fmt((v.end_ms - v.start_ms) / 60000, 0) + " min"));
      row.title = [v.driver || "Anonymous", count(v.attempts, "attempt"), v.reason, "Open OCPP messages"].filter(Boolean).join(" · ");
      row.append(id, status, energy);
      arrow(row);
      parent.append(row);
    }
    if (shown.length > view.limit) {
      parent.append(button("kw-more", "Show more visits", () => { view.limit += 12; render(); }));
    }
  }

  function interruptions(parent, faults) {
    const box = el("div", "pf-outages");
    box.append(title("Interruptions", fmt(faults.length)));
    if (!faults.length) box.append(el("p", "", "No faults or communications gaps in this window."));
    for (const [type, label] of [["FAULTED", "Faults"], ["OFFLINE", "Offline"]]) {
      const group = faults.filter(o => o.type === type);
      if (group.length) {
        box.append(el("div", "kw-summary", label + " · " + fmt(sum(group, "minutes")) + " min · " + count(group.length, "incident")));
      }
    }
    for (const o of faults.slice(0, view.allFaults ? faults.length : 5)) {
      const row = button("", null, () => openOutage(o));
      row.append(el("span", "", o.charger), el("time", "", time(o.start)),
        el("span", "", o.type === "OFFLINE" ? "Offline" : o.reason || "Fault"), el("b", "", fmt(o.minutes) + " min"));
      row.title = o.description || (o.type === "OFFLINE" ? "Open the last message before the gap" : "Open the fault");
      arrow(row);
      box.append(row);
    }
    parent.append(box);
    if (faults.length > 5) parent.append(button("kw-more", view.allFaults ? "Show longest five" : "All interruptions", () => {
      view.allFaults = !view.allFaults;
      render();
    }));
  }

  function portHealth(parent, ports) {
    const box = el("div", "kw-ports");
    box.append(title("Port uptime", "Rated power"));
    for (const p of ports.sort((a, b) => b.downtime - a.downtime)) {
      const row = button("", null, () => openPort(p.charger));
      const track = el("span", "kw-track");
      const fill = el("span");
      fill.style.width = (p.minutes ? 100 * p.uptime / p.minutes : 0) + "%";
      track.append(fill);
      row.append(el("span", "", p.charger), track, el("span", "", percent(p.uptime, p.minutes)),
        el("span", "", p.kw == null ? "—" : fmt(p.kw, 2) + " kW"));
      row.title = count(p.uptime, "minute") + " up · " + count(p.downtime, "minute") + " down · Open charger log";
      arrow(row);
      box.append(row);
    }
    parent.append(box);
  }

  render();
}
