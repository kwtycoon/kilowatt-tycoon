import { protocols } from "/js/protocol_model.js";

// Load the same passive F2 viewer as the WASM game. This page has its own
// document, queues and session. It never installs the campaign runtime.
let monitor;
function publish(snapshot) {
  if (!monitor) {
    protocols.ocpp.version =
      snapshot.protocol === "ocpp2.0.1"
        ? "2.0.1"
        : snapshot.protocol
          ? "1.6J"
          : "Offline";
    protocols.openadr.version = "3.1.0";
    protocols.ocpp.hint =
      "No station messages yet. Connect a test CSMS in hybrid or managed mode.";
    protocols.openadr.hint =
      "Connect a VTN to inspect utility signals and reports.";
    protocols.ocpi.hint =
      "Enable the OCPI test publisher to see inventory and billing events.";
    monitor = import("/js/protocol_feed.js");
  }
  document.body.classList.add("game-mode");
  window.__kwtycoon_bridge = { app_state: "Playing" };
  for (const e of snapshot.feed) {
    if (!Object.hasOwn(protocols, e.source) || !e.payload) continue;
    const key = "__kwtycoon_" + e.source + "_feed";
    const queue = (window[key] ??= []);
    const row = {
      timestamp: e.utc,
      action: e.action,
      site: e.site,
      direction: e.direction,
      visit: e.visit,
      transaction: e.transaction,
      driver_token: e.driver_token,
      outlet_session: e.attempt ? e.station + "-" + e.attempt : undefined,
      msg: JSON.stringify(e.payload),
    };
    if (e.source === "ocpp") row.id = e.station;
    if (e.source === "ocpi")
      Object.assign(row, {
        party_id: "KWT",
        object_type: e.object_type,
        session_id: e.transaction,
      });
    if (e.source === "openadr")
      Object.assign(row, {
        ven_id: e.site ? "site-" + e.site : e.resource,
        message_type: e.direction === "in" ? "Event" : "Report",
      });
    queue.push(row);
    if (queue.length > 512) queue.shift();
  }
}
const $ = (id) => document.getElementById(id);
const ids = [
  ["DC-01", "DC-02"],
  ["AC-01", "AC-02", "AC-03"],
];
const ctx = $("world").getContext("2d");
let data,
  maps,
  prev,
  site = 0,
  pad = 0,
  seq = 0,
  events = [],
  angle = true;
let received = 0,
  generation = 0;
const money = (n) =>
  n.toLocaleString("en-US", { style: "currency", currency: "USD" });
const local = () => data.state.sites[site];
const current = () => local().outlets[pad];
const stationName = () => ids[site][pad];
const order = () =>
  Object.values(data.state.calendar.orders).find(
    (o) =>
      o.site === site + 1 &&
      o.outlet === pad &&
      o.incident === local().incidents[pad] &&
      !["Resolved", "Cancelled"].includes(o.status),
  );
function status(u) {
  if (u.breaker_open) return "Breaker open";
  if (u.isolated) return u.restart ? "Restarting" : "Main breaker open";
  if (u.active_fault) return u.active_fault.replaceAll("_", " ");
  if (u.disabled) return "Withdrawn";
  if (u.charging) return u.kw > 0 ? "Charging" : "Suspended";
  return u.engaged !== null ? "Connected" : "Available";
}
function color(u) {
  if (u.disabled || u.active_fault) return "#ffb57c";
  return u.charging ? "#77dccb" : "#b1f881";
}
async function request(url, body) {
  const res = await fetch(
    url,
    body
      ? {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
        }
      : {},
  );
  if (res.status === 401) {
    showLogin();
    throw Error("Enter a valid access key.");
  }
  const text = await res.text();
  if (!res.ok) {
    if (res.status === 409) throw Error(JSON.parse(text).reason);
    throw Error(text);
  }
  return JSON.parse(text);
}
function showLogin() {
  document.body.classList.remove("game-mode");
  window.__kwtycoon_bridge = { app_state: "Loading", hud_hidden: true };
  for (const kind of Object.keys(protocols))
    window["__kwtycoon_" + kind + "_feed"] = null;
  $("events").replaceChildren();
  $("catalog").replaceChildren();
  generation++;
  $("console").hidden = true;
  $("login").hidden = false;
  $("logout").hidden = true;
  $("role").textContent = "";
  $("status").textContent = "Offline";
  data = prev = undefined;
  events = [];
  seq = 0;
}
$("login").onsubmit = async (e) => {
  e.preventDefault();
  try {
    await request("/login", { key: $("key").value });
    $("key").value = "";
    await enter();
  } catch (err) {
    $("error").textContent = err.message;
  }
};
$("logout").onclick = async () => {
  await request("/logout", {});
  showLogin();
};
async function enter() {
  maps = (await request("/api/maps")).maps;
  $("login").hidden = true;
  $("logout").hidden = false;
  $("console").hidden = false;
  const id = ++generation;
  async function poll() {
    if (id !== generation) return;
    try {
      const next = await request("/api/snapshot?after=" + seq);
      if (id !== generation) return;
      prev = data;
      data = next;
      received = performance.now();
      if (data.refresh) events = [];
      events = events.concat(data.feed).slice(-300);
      seq = data.sequence;
      publish(data);
      update();
    } catch (e) {
      $("status").textContent = "Reconnecting";
      $("status").className = "tag alert";
    }
    if (id === generation) setTimeout(poll, 180);
  }
  poll();
}
function feed() {
  const list = $("events");
  const lines = events
    .filter((e) => !$("filter").value || e.source === $("filter").value)
    .slice(-80)
    .reverse();
  list.replaceChildren(
    ...lines.map((e) => {
      const div = document.createElement("div"),
        time = document.createElement("b");
      time.textContent = e.utc.slice(11, 19) + "  ";
      div.append(
        time,
        [
          e.source,
          e.site ? ["Edison", "Santa Clarita"][e.site - 1] : "",
          e.station,
          e.direction,
          e.action,
          e.kw != null ? e.kw + " kW" : "",
          e.visit,
          e.driver_token,
          e.stage,
          e.transaction,
          e.reason || e.error || e.op,
          e.call,
        ]
          .filter(Boolean)
          .join("  "),
      );
      return div;
    }),
  );
  if (!lines.length) list.textContent = "Waiting for activity…";
}
$("filter").onchange = feed;
function update() {
  const s = local(),
    u = current(),
    peer = data.peers[stationName()];
  $("role").textContent = data.role;
  $("status").textContent = data.stale ? "Stale" : "● Live";
  $("status").className = "tag " + (data.stale ? "alert" : "live");
  $("title").textContent = s.name;
  $("mode").textContent = data.mode;
  $("sync").hidden = !(data.role === "admin" && data.can_import);
  $("grid").textContent =
    s.grid.current_kw.toFixed(1) +
    " kW import" +
    (s.import_limit_kw !== null
      ? " · " + s.import_limit_kw + " kW utility limit"
      : "") +
    (peer ? " · " + data.protocol : "");
  $("clock").textContent =
    data.utc.slice(11, 19) + " UTC   ·   " + data.tick + " ticks";
  document
    .querySelectorAll("[data-site]")
    .forEach((b) => b.classList.toggle("active", +b.dataset.site === site));
  const charge = s.outlets.reduce((t, o) => t + o.kw, 0),
    active = Object.values(s.visits);
  const stats = [
    [
      "Vehicle power",
      charge.toFixed(1) + " kW",
      s.grid.current_kva.toFixed(1) + " / " + s.limit + " kVA",
    ],
    [
      "Delivered",
      s.energy.vehicle.toFixed(2) + " kWh",
      s.sessions + " completed",
    ],
    [
      "On site",
      active.length,
      active.filter((d) => d.stage === "queue").length + " waiting",
    ],
    [
      "Network cash",
      money(data.state.cash_cents / 100),
      data.state.postings + " postings",
    ],
  ];
  $("stats").replaceChildren(
    ...stats.map(([name, value, caption], i) => {
      const box = document.createElement("div");
      box.className = "card";
      box.innerHTML = "<small></small><strong></strong><small></small>";
      box.children[0].textContent = name;
      box.children[1].textContent = value;
      box.children[2].textContent = caption;
      if (!i) {
        const meter = document.createElement("div");
        meter.className = "meter";
        meter.append(document.createElement("div"));
        meter.firstChild.style.width =
          Math.min(100, (s.grid.current_kva / s.limit) * 100) + "%";
        box.append(meter);
      }
      return box;
    }),
  );
  const following = $("follow").value;
  $("follow").replaceChildren(
    new Option("All vehicles", ""),
    ...Object.keys(s.visits).map((k) => new Option(k, k)),
  );
  if (s.visits[following]) $("follow").value = following;
  $("pads").replaceChildren(
    ...s.outlets.map((o, i) => {
      const b = document.createElement("button");
      b.className = "row compact" + (pad === i ? " chosen" : "");
      const tag = document.createElement("strong");
      tag.textContent = ids[site][i];
      tag.style.color = color(o);
      b.append(tag, status(o) + " · " + o.kw.toFixed(1) + " kW");
      b.onclick = () => {
        pad = i;
        $("result").textContent = "";
        update();
      };
      return b;
    }),
  );
  const seated = Object.entries(s.visits).find(
    ([, v]) => v.outlet === pad && v.stage === "seated",
  );
  const token = seated && (peer?.driver_token ?? s.driver_tokens[seated[0]]);
  $("selected").textContent = [
    u.leads.join(" / "),
    Math.round(u.wh) + " Wh",
    money(s.price) + "/kWh",
    token ? "Token " + token : "",
    u.limit !== null ? u.limit + " kW cap" : "",
    peer
      ? (peer.online ? "Online" : "Offline") + " · " + (peer.state || "idle")
      : "",
  ]
    .filter(Boolean)
    .join("  ·  ");
  $("controls").hidden = !["operator", "admin"].includes(data.role);
  $("controls").disabled = data.stale;
  $("breaker").textContent = u.breaker_open ? "Close breaker" : "Open breaker";
  $("main-breaker").textContent = s.main_breaker_open
    ? "Close main breaker"
    : "Open main breaker";
  $("availability").textContent = u.withdrawing ? "Restore" : "Withdraw";
  $("availability").disabled =
    u.isolated ||
    data.mode === "managed" ||
    (data.mode === "hybrid" && stationName() === "AC-03");
  $("limit").disabled = $("clear").disabled = data.mode !== "local";
  $("stop").disabled = data.mode !== "local" || !u.charging;
  $("jam").disabled = !u.charging;
  $("fault").disabled = !!u.active_fault || u.charging;
  const job = order(),
    incident = s.incidents[pad];
  $("tech").textContent =
    "Technician · " +
    s.technician.state +
    (job ? " / " + job.status : "") +
    (job?.eta != null
      ? " · ETA " + Math.max(0, Math.ceil((job.eta - data.tick) / 30)) + " s"
      : "");
  const canBook = data.role !== "viewer" && !data.stale;
  $("order").hidden = !canBook || !incident || !!job;
  $("dispatch").hidden = $("cancel").hidden =
    !canBook ||
    !job ||
    !["Requested", "NeedsRetry", "Approved", "Reschedule"].includes(job.status);
  $("dispatch").disabled = job?.status === "Approved";
  feed();
}
async function send(command) {
  $("result").textContent = "Pending…";
  try {
    const result = await request("/api/command", {
      op: crypto.randomUUID(),
      revision: data.revision,
      command,
    });
    $("result").textContent = result.pending
      ? "Pending"
      : "Applied at tick " + result.tick;
  } catch (e) {
    $("result").textContent = e.message;
  }
}
function input(kind, values = {}) {
  return send({
    type: "site",
    site: site + 1,
    input: { kind, outlet: pad, ...values },
  });
}
$("sync").onclick = async () => {
  $("sync").disabled = true;
  $("catalog").textContent = "Reading partner inventory…";
  try {
    const result = await request("/api/import", {});
    const rows = Object.values(result.rows);
    const list = document.createElement("details"),
      heading = document.createElement("summary");
    heading.textContent =
      rows.length +
      " connectors staged · " +
      rows.filter((r) => r.conflict || !r.model).length +
      " need review";
    list.append(heading);
    for (const row of rows) {
      const item = document.createElement("div");
      item.textContent = [
        row.ids.slice(2).join(" / "),
        row.model || "Unknown",
        row.conflict ? "Conflict" : "",
        row.status,
      ]
        .filter(Boolean)
        .join(" · ");
      list.append(item);
    }
    $("catalog").replaceChildren(list);
  } catch (e) {
    $("catalog").textContent = e.message;
  } finally {
    $("sync").disabled = false;
  }
};
$("limit").onclick = () =>
  input("limit", { kw: Number($("kw").value), until: null });
$("clear").onclick = () => input("limit", { kw: null, until: null });
$("breaker").onclick = () => input("breaker", { open: !current().breaker_open });
$("main-breaker").onclick = () =>
  send({
    type: "site",
    site: site + 1,
    input: { kind: "main_breaker", open: !local().main_breaker_open },
  });
$("availability").onclick = () =>
  input("availability", { enabled: current().withdrawing });
$("stop").onclick = () => input("stop", { attempt: current().attempt });
$("fault").onclick = () => input("fault");
$("jam").onclick = () => input("jam");
$("setprice").onclick = () =>
  send({
    type: "site",
    site: site + 1,
    input: { kind: "price", price: Number($("price").value) },
  });
$("order").onclick = () =>
  send({
    type: "order",
    site: site + 1,
    outlet: pad,
    incident: local().incidents[pad],
    priority: 1,
    id: crypto.randomUUID(),
  });
for (const id of ["dispatch", "cancel"])
  $(id).onclick = () => {
    const job = order();
    if (job)
      send({
        type: "dispatch",
        id: job.id,
        revision: job.revision,
        window: id === "cancel" ? null : [data.tick, data.tick + 108000],
      });
  };
document.querySelectorAll("[data-site]").forEach(
  (b) =>
    (b.onclick = () => {
      site = Number(b.dataset.site);
      pad = 0;
      $("follow").value = "";
      $("result").textContent = "";
      update();
    }),
);
$("angle").onclick = () => {
  angle = !angle;
  $("angle").textContent = angle ? "Top down" : "Perspective";
};

// Both views project the same world coordinates. Interpolate between two
// completed observations, with no extrapolation if the host stops ticking.
function draw(now) {
  requestAnimationFrame(draw);
  if (!data) return;
  const map = maps[site],
    s = local(),
    old = prev?.state.sites[site];
  const canvas = ctx.canvas,
    w = canvas.clientWidth,
    h = canvas.clientHeight,
    ratio = devicePixelRatio;
  if (!w || !h) return;
  if (
    canvas.width !== Math.round(w * ratio) ||
    canvas.height !== Math.round(h * ratio)
  ) {
    canvas.width = Math.round(w * ratio);
    canvas.height = Math.round(h * ratio);
  }
  ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const mix = Math.min(
    1,
    (now - received) / Math.max(1, ((s.tick - (old?.tick || 0)) * 1000) / 30),
  );
  const point = ([x, y]) => [
    (x - map.origin[0]) / map.tile,
    (y - map.origin[1]) / map.tile,
  ];
  const vehicles = Object.entries(s.visits).map(([id, d]) => {
    const previous = old?.visits[id] || d;
    const [x, y] = point(
      d.position.map(
        (v, i) => previous.position[i] + mix * (v - previous.position[i]),
      ),
    );
    return { ...d, x, y, id };
  });
  const target = vehicles.find((v) => v.id === $("follow").value);
  const scale = target
    ? Math.min(w, h) / 6
    : Math.min(
        (w - 28) / (map.width + (angle ? map.height * 0.36 : 0)),
        (h - 94) / (map.height * (angle ? 0.68 : 1)),
      );
  const cx = target ? target.x : (map.width - 1) / 2,
    cy = target ? target.y : (map.height - 1) / 2;
  const project = (x, y, z = 0) => [
    w / 2 + scale * (x - cx - (angle ? 0.36 * (y - cy) : 0)),
    h / 2 + 9 - scale * ((angle ? 0.68 : 1) * (y - cy) + (angle ? z * 0.8 : 0)),
  ];
  function polygon(points, fill) {
    ctx.beginPath();
    points.forEach((p, i) => (i ? ctx.lineTo(...p) : ctx.moveTo(...p)));
    ctx.closePath();
    ctx.fillStyle = fill;
    ctx.fill();
  }
  function block(x, y, width, depth, height, top, side, turn = 0, base = 0) {
    const corners = [
      [-1, -1],
      [1, -1],
      [1, 1],
      [-1, 1],
    ].map(([a, b]) => [
      x + (Math.cos(turn) * a * width) / 2 - (Math.sin(turn) * b * depth) / 2,
      y + (Math.sin(turn) * a * width) / 2 + (Math.cos(turn) * b * depth) / 2,
    ]);
    const low = corners.map((c) => project(...c, base)),
      high = corners.map((c) => project(...c, height + base));
    if (height && angle)
      for (let i = 0; i < 4; i++) {
        const j = (i + 1) % 4;
        polygon([low[i], low[j], high[j], high[i]], side);
      }
    polygon(high, top);
  }
  const occupied = [];
  function label(x, y, z, text, fill) {
    const [ax, ay] = project(x, y, z);
    if (ax < 0 || ax > w || ay < 0 || ay > h) return;
    ctx.font = "600 11px system-ui";
    ctx.textAlign = "center";
    const width = ctx.measureText(text).width + 14;
    const px = Math.max(width / 2 + 5, Math.min(w - width / 2 - 5, ax));
    let py = Math.max(60, Math.min(h - 46, ay));
    const direction = ay > h / 2 ? -1 : 1;
    while (
      occupied.some(
        (o) =>
          Math.abs(o[0] - px) < (o[2] + width) / 2 + 4 &&
          Math.abs(o[1] - py) < 23,
      )
    )
      py += 24 * direction;
    occupied.push([px, py, width]);
    if (py !== ay || px !== ax) {
      ctx.beginPath();
      ctx.moveTo(ax, ay);
      ctx.lineTo(px, py);
      ctx.strokeStyle = fill;
      ctx.lineWidth = 1;
      ctx.stroke();
    }
    ctx.fillStyle = "#0c1716ef";
    ctx.beginPath();
    ctx.roundRect(px - width / 2, py - 10, width, 20, 5);
    ctx.fill();
    ctx.fillStyle = fill;
    ctx.fillText(text, px, py + 4);
  }
  block(
    (map.width - 1) / 2,
    (map.height - 1) / 2,
    map.width + 0.22,
    map.height + 0.22,
    0.3,
    "#486750",
    "#162c23",
    0,
    -0.32,
  );
  for (const [x, y, kind, tile] of map.cells) {
    if (kind === "land") {
      if (tile === "ChargerPad")
        block(x, y, 0.9, 0.84, 0.03, "#8d9f95", "#596963");
      if (tile === "Grass" && (x + y * 3) % 5 === 0) {
        block(x - 0.17, y + 0.25, 0.13, 0.032, 0, "#5a795c");
        block(x - 0.03, y + 0.14, 0.13, 0.032, 0, "#5a795c");
      }
      continue;
    }
    block(
      x,
      y,
      1.005,
      1.005,
      0,
      kind === "road" ? "#283433" : kind === "bay" ? "#637a73" : "#40504e",
    );
    if (kind === "bay") {
      for (const dir of [-1, 1])
        block(x + 0.44 * dir, y, 0.038, 0.94, 0, "#acbdb0");
    } else if (kind === "road") block(x, y, 0.42, 0.033, 0, "#c6b177");
  }
  for (const [x, y] of [map.entry, map.exit])
    block(x, y, 0.68, 0.24, 0, "#7cc5af");
  const labels = [];
  for (const [x, y, , tile] of map.cells) {
    if (tile === "StreetTree") {
      block(x + 0.15, y - 0.08, 0.84, 0.67, 0, "#33473b");
      block(x, y, 0.16, 0.16, 0.6, "#7e6653", "#5a4b3e");
      block(x, y, 0.72, 0.69, 0.61, "#82ac72", "#3b6748", 0, 0.53);
      block(x, y, 0.49, 0.46, 0.31, "#93c27d", "#568457", 0, 1.11);
    }
    if (tile === "TransformerPad") {
      block(x + 0.5, y + 0.5, 1.88, 1.86, 0.09, "#929f93", "#697468");
      block(x + 0.5, y + 0.5, 1.54, 1.21, 0.91, "#adbbb1", "#768681", 0, 0.08);
      for (const i of [-0.56, -0.36, -0.16, 0.04, 0.24, 0.44, 0.64])
        block(
          x + 0.5 + i,
          y + 0.5,
          0.08,
          1.16,
          0.05,
          "#74847a",
          "#43554b",
          0,
          1,
        );
      block(
        x + 0.5,
        y - 0.125,
        0.39,
        0.04,
        0.25,
        "#ffe793",
        "#dac24e",
        0,
        0.49,
      );
      if (w > 560)
        labels.push([
          x + 0.5,
          y + 0.5,
          1.9,
          s.grid.current_kva.toFixed(1) + " kVA",
          "#ffe793",
        ]);
    }
  }
  for (const [i, u] of s.outlets.entries()) {
    const [x, y] = u.pad;
    block(x, y, 0.94, 0.86, 0.08, "#969e91", "#667c70");
    block(x, y, 0.54, 0.39, 0.78, "#f1f3df", "#bbc8c1");
    block(x, y - 0.22, 0.39, 0.05, 0.34, "#132b26", "#152820", 0, 0.35);
    block(x, y, 0.54, 0.42, 0.08, color(u), "#245640", 0, 0.83);
    const caption =
      scale > 56
        ? ids[site][i] + " · " + u.kw.toFixed(1) + " kW"
        : ids[site][i];
    labels.push([x, y + (angle ? 0.1 : 1), 1.85, caption, color(u)]);
  }
  vehicles.sort((a, b) => b.y - a.y);
  for (const v of vehicles) {
    const { x, y, heading: t } = v;
    const body =
      v.id === target?.id
        ? "#ffb57c"
        : ["#ecebd2", "#b1caec", "#eab08b", "#a8e5c7"][
            parseInt(v.id.slice(-1), 16) % 4
          ] || "#e6eaea";
    block(x + 0.06, y - 0.07, 1.11, 0.62, 0, "#1b2725", null, t);
    for (const a of [-0.32, 0.32])
      for (const b of [-0.27, 0.27]) {
        block(
          x + a * Math.cos(t) - b * Math.sin(t),
          y + a * Math.sin(t) + b * Math.cos(t),
          0.19,
          0.09,
          0.16,
          "#1d2829",
          "#192022",
          t,
        );
      }
    block(x, y, 1.06, 0.53, 0.23, body, "#789187", t);
    block(x, y, 0.71, 0.46, 0.18, "#294a4d", "#1b383d", t, 0.23);
    block(x, y, 0.43, 0.42, 0.03, body, "#cdd4c7", t, 0.41);
    const u = s.outlets[v.outlet];
    if (u && v.stage !== "drive" && v.stage !== "depart") {
      const [a, b] = u.pad;
      const progress = Math.max(
        0,
        Math.min(1, (v.cursor - 2.25) / 2.39, (6.66 - v.cursor) / 1.5),
      );
      if (u.engaged !== null) {
        ctx.strokeStyle = "#101d1a";
        ctx.lineWidth = 3;
        ctx.beginPath();
        ctx.moveTo(...project(a, b, 0.4));
        ctx.quadraticCurveTo(
          ...project((x + a) / 2 + 0.34, (b + y) / 2),
          ...project(x + 0.22, y, 0.2),
        );
        ctx.stroke();
      }
      if (v.cursor > 2.25 && v.cursor < 9.8) {
        const px = x + 0.4 + (a - x) * progress,
          py = y + (b - y) * progress;
        block(px, py, 0.14, 0.16, 0.32, "#ee9f66", "#ee9f66");
        block(px, py, 0.15, 0.16, 0.11, "#faddaf", "#e6bd93", 0, 0.32);
      }
    }
    if (target === v || v.stage === "queue" || v.stage === "stuck")
      labels.push([
        x,
        y - 0.92,
        0,
        v.id + " · " + v.stage.replaceAll("_", " "),
        body,
      ]);
  }
  if (s.technician.position) {
    const [x, y] = point(s.technician.position);
    block(x, y, 0.21, 0.23, 0.36, "#ffe67c", "#f7b748");
    labels.push([x, y, 0.9, s.technician.state, "#ffe67c"]);
  }
  for (const l of labels) label(...l);
}
requestAnimationFrame(draw);
enter().catch(() => {});
