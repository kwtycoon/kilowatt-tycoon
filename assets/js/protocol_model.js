// The curtain is a passive consumer. Keep wire strings intact for inspection,
// DuckDB and exports. Only the small decoded index is used for live rendering.
export const protocols = {
  ocpp: { title: "OCPP", version: "1.6J", scope: "All chargers", label: "Charger",
    view: "Chargers", headings: ["Charger", "Status", "Updated", "Last reading"],
    hint: "Build a charger to see it start up. Open the station for transactions and meter readings.",
    columns: ["timestamp", "id", "action", "msg"] },
  openadr: { title: "OpenADR", version: "3.1", scope: "All sites", label: "Site",
    view: "Signals", headings: ["UTC", "Signal", "Source", "Latest value"],
    hint: "Grid rates arrive when a station opens. Add solar or storage to see generation and battery reports.",
    columns: ["timestamp", "ven_id", "message_type", "action", "msg"] },
  ocpi: { title: "OCPI", version: "2.3.0", scope: "All chargers", label: "EVSE",
    view: "Sessions", headings: ["Session", "State", "EVSE", "Energy · cost"],
    hint: "Place a charger to publish its location. Each completed visit generates a charge detail record.",
    columns: ["timestamp", "party_id", "object_type", "action", "msg", "session_id"] },
};

export const portColumns = ["charge_point_id", "location_id", "port_id", "connector_id",
  "connector_type", "commissioned_ts", "decommissioned_ts", "max_power_kw"];
const list = value => Array.isArray(value) ? value : [];
const clock = ms => Number.isFinite(ms) ? new Date(ms).toISOString().slice(11, 19) : "—";
const present = value => value != null && value !== "";
const join = (...values) => values.filter(present).join(" · ");
const number = value => present(value) && Number.isFinite(Number(value)) ? Number(value) : null;
const formats = Array.from({ length: 7 }, (_, maximumFractionDigits) =>
  new Intl.NumberFormat("en-US", { maximumFractionDigits }));
export const fmt = (value, decimals = 1) => number(value) == null ? "—" : formats[decimals].format(value);
const measure = (value, unit, decimals) => number(value) == null ? "" :
  fmt(value, decimals) + (unit === "%" ? "" : " ") + unit;
export const money = (value, currency = "USD", digits = 2) => number(value) == null ? "—" :
  (currency === "USD" ? "$" : currency + " ") + Number(value).toFixed(digits);
const rate = (value, currency) => money(value, currency, 3).replace(/(\.\d\d)0$/, "$1") + "/kWh";
// Locations and grid targets use site-N. Incident records carry SiteId(N).
function siteOf(id) {
  const match = String(id ?? "").match(/site-(\d+)|^SiteId\((\d+)\)$/i);
  return match && "site-" + (match[1] || match[2]);
}
const pretty = s => String(s ?? "").replaceAll("_", " ").toLowerCase().replace(/^./, c => c.toUpperCase());
const problem = s => /fault|error|reject|fail|unavailable|fire|alert|invalid|suspend|attack|offline|out_?of_?order|powerloss|shutdown|demand limit/i.test(s);

export function parseMessage(entry) {
  if (typeof entry.msg !== "string") return entry.msg;
  try { return JSON.parse(entry.msg); } catch { return entry.msg; }
}

function meter(payload) {
  const readings = {};
  for (const point of list(payload.meterValue ?? payload.meter_value)) {
    for (const sample of list(point?.sampledValue ?? point?.sampled_value)) {
      const value = number(sample?.value);
      if (value == null) continue;
      const unit = sample.unitOfMeasure?.unit ?? sample.unit;
      const v = value * 10 ** (sample.unitOfMeasure?.multiplier ?? 0);
      if (!Number.isFinite(v)) continue;
      switch (sample.measurand ?? "Energy.Active.Import.Register") {
        case "Energy.Active.Import.Register": readings.energy = unit === "kWh" ? v : v / 1000; break;
        case "Power.Active.Import": readings.power = unit === "kW" ? v : v / 1000; break;
        case "Voltage": readings.voltage = v; break;
        case "Current.Import": readings.amps = v; break;
        case "SoC": readings.soc = v; break;
      }
    }
  }
  return readings;
}

function decodeOcpp(entry, frame) {
  const [type, id, name, body, description] = list(frame);
  const action = type === 3 ? "CallResult" : type === 4 ? "CallError" : entry.action || name || "Frame";
  const payload = (type === 3 ? name : body) ?? {};
  const transaction = payload.transactionId ?? payload.transaction_id ?? payload.transactionInfo?.transactionId;
  const status = type === 4 ? name : payload.status ?? payload.connectorStatus ?? payload.idTagInfo?.status ?? payload.idTokenInfo?.status;
  const error = payload.errorCode ?? payload.error_code;
  const row = { action, source: entry.id, charger: entry.id, status, transaction, type,
    pairKey: present(id) ? JSON.stringify([entry.id, id]) : null, group: "Control",
    at: Date.parse(payload.timestamp ?? list(payload.meterValue)[0]?.timestamp),
    note: join(status, error && error !== "NoError" ? error : "", transaction != null ? "Txn " + transaction : "") };
  if (type === 4) row.note = join(name, description);
  if (type === 3 && !row.note) row.note = payload.currentTime ? "Clock synced" : "Acknowledged";
  switch (action) {
    case "BootNotification":
      row.group = "Station";
      row.note = payload.chargePointModel ?? payload.charge_point_model ?? payload.chargingStation?.model;
      break;
    case "StatusNotification":
      row.group = "Station";
      row.note = join(row.note, payload.info);
      break;
    case "Heartbeat": row.group = "Heartbeat"; row.note = "Keep-alive"; break;
    case "TransactionEvent":
      row.phase = payload.eventType;
      row.tag = payload.idToken?.idToken;
      row.group = "Transactions";
      Object.assign(row, meter(payload));
      row.note = join(row.phase, payload.triggerReason, measure(row.power, "kW"), measure(row.energy, "kWh", 3),
        measure(row.soc, "%"));
      break;
    case "MeterValues":
      row.group = "Metering";
      Object.assign(row, meter(payload));
      row.note = join(measure(row.power, "kW"), measure(row.energy, "kWh", 2), measure(row.soc, "%"));
      break;
    case "StartTransaction":
    case "RequestStartTransaction":
    case "RemoteStartTransaction":
    case "Authorize":
      row.group = "Transactions";
      row.tag = payload.idTag ?? payload.id_tag ?? payload.idToken?.idToken;
      row.note = row.tag;
      if (payload.meterStart != null) row.register = payload.meterStart / 1000;
      break;
    case "StopTransaction":
    case "RequestStopTransaction":
    case "RemoteStopTransaction":
      row.group = "Transactions";
      if (payload.meterStop != null) row.register = payload.meterStop / 1000;
      row.note = join(row.note, payload.reason);
      break;
    case "DataTransfer": row.note = payload.data ?? row.note; break;
    case "SetChargingProfile": {
      const profile = payload.csChargingProfiles ?? payload.cs_charging_profiles ?? payload.chargingProfile;
      const schedules = profile?.chargingSchedule ?? profile?.charging_schedule;
      const schedule = Array.isArray(schedules) ? schedules[0] : schedules;
      const limit = (schedule?.chargingSchedulePeriod ?? schedule?.charging_schedule_period)?.[0]?.limit;
      const unit = schedule?.chargingRateUnit ?? schedule?.charging_rate_unit;
      row.note = unit === "A" ? measure(limit, "A") : measure(number(limit) == null ? null : limit / 1000, "kW");
      break;
    }
  }
  row.issue = type === 4 || problem(status) || problem(payload.reason) || problem(payload.info) ||
    (present(error) && error !== "NoError") || problem(action);
  return row;
}

const adrNames = {
  NET_IMPORT_KW: "Grid import", NET_IMPORT_KVA: "Apparent power", PEAK_DEMAND_KW: "15-min peak",
  GENERATION_KW: "Generation", TOTAL_GENERATED_KWH: "Generated", SOC_PERCENT: "Battery charge",
  POWER_KW: "Battery power", EXPORT_KW: "Export", EXPORT_RATE: "Export rate", EXPORT_PRICE: "Export rate",
  GHG: "Carbon intensity", DISPATCH_SETPOINT: "Dispatch", CHARGE_STATE_SETPOINT: "Target charge",
  DISCHARGE_KW: "Discharge", IMPORT_CAPACITY_LIMIT: "Import limit", EXPORT_CAPACITY_AVAILABLE: "Export capacity",
};
function adrUnit(key, unit) {
  if (key.includes("PRICE") || key === "EXPORT_RATE" || unit === "$/kWh") return "$/kWh";
  if (key === "GHG") return "g CO₂/kWh";
  if (/_PERCENT$|CHARGE_STATE/.test(key)) return "%";
  if (key.endsWith("_KWH") || key === "USAGE" || unit === "KWH") return "kWh";
  if (key === "DEMAND" || (key === "IMPORT_CAPACITY_LIMIT" && unit === "KW")) return "kW";
  if (key.endsWith("_KVA") || key === "IMPORT_CAPACITY_LIMIT" || unit === "KVA") return "kVA";
  if (/_KW($|_PEAK)|DISPATCH_SETPOINT|EXPORT_CAPACITY_AVAILABLE/.test(key) || unit === "KW") return "kW";
  return unit;
}
function adrValue(key, value, unit) {
  if (number(value) == null) return String(value ?? "");
  unit = adrUnit(key, unit);
  if (unit === "$/kWh") return rate(value);
  return unit ? measure(value, unit) : fmt(value, 3);
}

// Events carry intervals directly. Reports have a separate set per resource.
// Show every interval in the inspector and index the last value of each type.
function adrReadings(obj) {
  const readings = [];
  const units = new Map(list(obj.payloadDescriptors).map(d => [d?.payloadType, d?.units]));
  const add = (item, resource) => {
    const key = item?.type ?? item?.valueType ?? item?.value_type;
    const value = item?.values?.[0];
    if (typeof key !== "string" || !key || !present(value)) return;
    readings.push({ key, value, label: join(resource, adrNames[key] || pretty(key)),
      text: adrValue(key, value, units.get(key)) });
  };
  for (const item of list(obj.attributes)) add(item);
  for (const part of [obj, ...list(obj.resources)]) {
    for (const interval of list(part?.intervals)) {
      for (const item of list(interval?.payloads)) add(item, part.resourceName);
    }
  }
  return readings;
}

function decodeAdr(entry, obj) {
  const readings = adrReadings(obj);
  const values = Object.fromEntries(readings.map(r => [r.key, r.value]));
  const action = entry.action || obj.eventName || entry.message_type || "Message";
  const source = entry.ven_id || obj.clientName || "vtn";
  const group = entry.message_type || pretty(obj.objectType) || "Other";
  const site = siteOf(source) || siteOf(obj.targets?.[0]?.values?.[0] ?? obj.targets?.[0]);
  let note = join(...readings.slice(0, 2).map(r => r.text)) || obj.programLongName ||
    obj.programName || obj.resourceName || obj.venName || obj.eventName;
  if (action === "Grid Telemetry") {
    note = join(measure(values.NET_IMPORT_KW, "kW in"), measure(values.EXPORT_KW, "kW out"));
  } else if (action === "BESS Telemetry") {
    note = join(measure(values.SOC_PERCENT, "%"), measure(values.POWER_KW, "kW"), values.MODE);
  } else if (action === "Price Signal") {
    note = join(note, obj.eventName?.replace(/^TOU-/, ""));
  } else if (action === "Customer Price Signal") {
    note = join(note, obj.eventName?.replace(/^CustomerPrice-/, "").replace(/-\d+$/, ""));
  } else if (action === "Grid Alert") {
    note = obj.eventName || note;
  }
  return { action, source, site, group, note, values, issue: problem(action) || problem(values.OPERATING_STATE) };
}

function decodeOcpi(entry, obj, sessions) {
  const action = entry.action || entry.object_type || "Message";
  const session = entry.session_id ?? obj.session_id ?? (entry.object_type === "Session" ? obj.id : null);
  const start = sessions.get(session);
  const party = entry.party_id || obj.party_id;
  // The game adds the name its charger has in the OCPP log.
  const charger = entry.charger ?? obj.evse_uid ?? obj.cdr_location?.evse_uid ??
    (entry.action === "Location PUT" ? null : obj.evses?.[0]?.uid) ?? start?.charger;
  const site = siteOf(obj.site_id ?? obj.location_id ?? obj.cdr_location?.id ?? obj.id) ?? start?.site;
  const tariff = entry.object_type === "Tariff" ? obj.id : obj.charging_periods?.[0]?.tariff_id;
  const dimensions = list(obj.charging_periods?.[0]?.dimensions);
  const hours = number(obj.total_time ?? dimensions.find(d => d?.type === "TIME")?.volume);
  const power = number(dimensions.find(d => d?.type === "POWER")?.volume);
  const soc = number(list(list(obj.charging_periods).at(-1)?.dimensions).find(d => d?.type === "STATE_OF_CHARGE")?.volume);
  const cost = number(obj.total_cost?.before_taxes);
  const currency = obj.currency || start?.currency || "USD";
  const energy = number(obj.total_energy ?? obj.kwh);
  const status = obj.status || obj.result;
  const incident = entry.object_type === "Incident";
  let note = incident ? join(obj.attack_type, obj.mitigation) : join(status, obj.id);
  switch (action) {
    case "Location PUT": note = join(obj.name, obj.city); break;
    case "Tariff PUT":
    case "Tariff PUT (Fleet)": note = obj.tariff_alt_text?.[0]?.text || obj.id; break;
    case "EVSE Status": note = status; break;
    case "Session started": note = join(session, obj.cdr_token?.uid); break;
    case "Session PUT": note = energy ? join(measure(energy, "kWh", 2), status) :
      join(session, obj.cdr_token?.party_id, obj.auth_method); break;
    case "Session update":
    case "CDR":
    case "Session PATCH":
    case "CDR POST": note = join(measure(energy, "kWh", 2), measure(soc, "%"), cost == null ? "" : money(cost, currency),
      measure(obj.total_time == null ? null : obj.total_time * 60, "min", 0)); break;
  }
  return { action, session, site, charger, tariff, energy, hours, power, soc, currency, cost, status, note, party,
    source: charger || (incident && site) || party, group: entry.object_type || "Other",
    issue: incident || problem(status) || problem(action) };
}

// Pair calls by both charger and message ID. A heartbeat on another charger
// can interleave a request and its confirmation. Keep each original CSV row.
export class Feed {
  constructor(kind, byteLimit = 16 * 1024 * 1024) {
    this.kind = kind;
    this.byteLimit = byteLimit;
    this.bytes = 0;
    this.received = 0;
    this.records = [];
    this.pairs = new Map();
    this.sessions = new Map();
    this.registers = new Map();
  }

  append(entries) {
    for (const entry of entries) {
      if (!entry || typeof entry !== "object") continue;
      const obj = parseMessage(entry);
      let row;
      try {
        if (!obj || typeof obj !== "object") throw new Error("Unparsed message");
        if (this.kind === "ocpp") row = decodeOcpp(entry, obj);
        if (this.kind === "openadr") row = decodeAdr(entry, obj);
        if (this.kind === "ocpi") row = decodeOcpi(entry, obj, this.sessions);
      } catch {
        // An unreadable payload should still be searchable, copyable and exportable.
        row = { source: entry.id ?? entry.ven_id ?? entry.party_id, group: "Other",
          action: entry.action || "Message", issue: true, note: "Unparsed payload" };
      }
      if (!row.site && Number.isInteger(entry.site)) row.site = "site-" + entry.site;
      row.seq = ++this.received;
      row.entry = entry;
      row.kind = this.kind;
      // Use simulated UTC, including when the player is in a different time zone.
      row.ms = Date.parse(entry.timestamp);
      row.time = clock(row.ms);
      // An offline charger sends its transactions later. Charts and visits
      // use the time inside the message. The stream shows when it arrived.
      if (!Number.isFinite(row.at)) row.at = row.ms;
      row.size = String(entry.msg || "").length + 128;
      this.bytes += row.size;
      if (this.kind === "ocpp" && row.charger) {
        const register = row.energy ?? row.register;
        if (register != null) this.registers.set(row.charger, register);
        if (row.action === "StatusNotification") row.register = this.registers.get(row.charger);
      }
      if (row.pairKey) {
        const call = this.pairs.get(row.pairKey);
        if (row.type === 2) this.pairs.set(row.pairKey, row);
        if (call && (row.type === 3 || row.type === 4)) {
          // A paused view can still reference the original unanswered call.
          // Replace it in the live array without changing that snapshot.
          row.request = { ...call, reply: row };
          this.records[call.seq - this.records[0].seq] = row.request;
          this.pairs.delete(row.pairKey);
        }
      }
      if (row.session && (row.action === "Session PUT" || row.action === "Session started" || row.action === "START_SESSION POST")) {
        this.sessions.set(row.session, row);
      }
      this.records.push(row);
    }
    // Remove in batches rather than shifting a long array on every sample.
    let count = 0;
    while (this.bytes > this.byteLimit && count < this.records.length) {
      const gone = this.records[count++];
      if (this.pairs.get(gone.pairKey) === gone) this.pairs.delete(gone.pairKey);
      if (this.sessions.get(gone.session) === gone) this.sessions.delete(gone.session);
      if (gone.reply) {
        this.records[gone.reply.seq - this.records[0].seq] = { ...gone.reply, request: null };
      }
      this.bytes -= gone.size;
    }
    if (count) this.records.splice(0, count);
  }
}

export function inScope(row, scope) {
  if (!scope) return true;
  return (row.kind === "openadr" ? row.site : row.charger) === scope;
}

export const transactionId = row => row?.transaction ?? row?.reply?.transaction;

const beginsTransaction = r => r.action === "StartTransaction" || r.phase === "Started";
const endsTransaction = r => r.action === "StopTransaction" || r.phase === "Ended";
const beginsSession = r => r.action === "Session PUT" || r.action === "Session started";

// OCPP and OCPI number visits independently. The network sends an attempt
// ID. The offline game dates StartTransaction one second before Charging.
export function relatedVisit(row, ocpp, ocpi) {
  const txn = transactionId(row);
  if (!row.charger || (txn == null && !row.session)) return;
  const call = r => beginsTransaction(r) && r.charger === row.charger;
  const session = r => beginsSession(r) && r.charger === row.charger;
  const request = row.kind === "ocpp" && ocpp.find(r => call(r) && transactionId(r) === txn);
  const start = row.kind === "ocpi" && ocpi.find(r => session(r) && r.session === row.session);
  if (!request && !start) return;
  const same = (a, b) => {
    // The network also supplies a stable physical attempt. A delayed
    // confirmation can be more than a second after the station's start.
    if (a.entry.outlet_session) return a.entry.outlet_session === b.session;
    if (Math.abs(a.at - b.at) > 1000 || !Number.isFinite(a.at + b.at)) return false;
    const token = parseMessage(b.entry)?.cdr_token?.uid;
    return token && token !== "000000000000" && a.tag === "VID:" + token;
  };
  return request
    ? ocpi.find(r => session(r) && same(request, r))
    : ocpp.find(r => call(r) && same(r, start));
}

function matchesVisit(row, filter) {
  const { period } = filter;
  return inScope(row, filter.scope) && (!period || (row.ms >= period.start && row.ms <= period.end)) &&
    (!filter.session || filter.session === row.session) &&
    (filter.transaction == null || filter.transaction === transactionId(row));
}

// Compare independent measurements only after relatedVisit has identified
// both starts. A register is cumulative and reported to the nearest Wh.
// The grid meter includes other vehicles, solar and storage at this site.
export function visitCheck(row, related, ocpp, ocpi, openadr) {
  if (!related || !(endsTransaction(row) || row.group === "CDR")) return;
  const txn = transactionId(row.kind === "ocpp" ? row : related);
  const id = row.session ?? related.session;
  if (txn == null || !id) return;
  const station = r => r.charger === row.charger && transactionId(r) === txn;
  const visit = r => r.charger === row.charger && r.session === id;
  const start = ocpp.find(r => beginsTransaction(r) && station(r));
  const stop = ocpp.find(r => endsTransaction(r) && station(r));
  const session = ocpi.find(r => beginsSession(r) && visit(r));
  const receipt = ocpi.find(r => r.group === "CDR" && visit(r));
  const opening = start?.register ?? start?.energy;
  const closing = stop?.register ?? stop?.energy;
  if (opening == null || closing == null || !session || receipt?.energy == null) return;

  const wh = Math.round((closing - opening) * 1000);
  const difference = wh - Math.round(receipt.energy * 1000);
  // OCPP 1.6 rounds each cumulative reading to whole Wh. Subtracting
  // them can move the delta by strictly less than 1 Wh. A zero opening
  // cannot round up from a negative register. Compare the unrounded CDR
  // in kWh so an exact 1 Wh discrepancy stays outside both bounds.
  const rounding = difference !== 0 && start.action === "StartTransaction" && stop.action === "StopTransaction" &&
    receipt.energy >= 0 && receipt.energy > (wh - 1) / 1000 &&
    receipt.energy < (wh + (opening === 0 ? 0.5 : 1)) / 1000;
  const period = { start: session.ms, end: receipt.ms, id };
  const site = receipt.site ?? session.site;
  let peak;
  for (const r of openadr) {
    if (!site || r.site !== site || r.ms < period.start || r.ms > period.end) continue;
    if (r.action !== "Grid Telemetry" && r.action !== "Report") continue;
    const power = number(r.values?.NET_IMPORT_KW ?? r.values?.DEMAND);
    if (power != null && (!peak || power > peak.power)) peak = { source: r.source, action: r.action, power };
  }
  const end = parseMessage(stop.entry)?.[3];
  return {
    difference, rounding, metered: measure(wh / 1000, "kWh", 3), reason: end?.transactionInfo?.stoppedReason ?? end?.reason,
    reported: measure(receipt.energy, "kWh", rounding ? 6 : 3), billed: money(receipt.cost, receipt.currency),
    peak: peak && measure(peak.power, "kW", 2),
    grid: peak && { scope: site, origin: peak.source, signal: peak.action, period },
  };
}

// All filters work on the retained data, not just the visible page.
// Search terms can span the decoded fields and either half of an OCPP exchange.
export function filterRows(rows, filter = {}) {
  const { group, search = "" } = filter;
  const terms = search.toLowerCase().trim().split(/\s+/).filter(Boolean);
  return rows.filter(row => {
    if (row.request || !matchesVisit(row, filter)) return false;
    if (filter.signal && (filter.signal !== row.action || filter.origin !== row.source)) return false;
    if (group === "Issues" ? !(row.issue || row.reply?.issue) : group && group !== row.group) return false;
    if (!terms.length) return true;
    const text = [row.action, row.source, row.time, row.entry.timestamp, row.session, row.site,
      row.note, row.party, row.entry.driver_token, row.entry.msg, row.reply?.entry.msg].join(" ").toLowerCase();
    return terms.every(term => text.includes(term));
  });
}

export function csv(columns, records) {
  const escape = value => {
    const s = String(value ?? "");
    return /[",\r\n]/.test(s) ? '"' + s.replaceAll('"', '""') + '"' : s;
  };
  return [columns.join(","), ...records.map(r => columns.map(k => escape(r[k])).join(","))].join("\r\n");
}

function sample(series, row, value, seq = row.seq) {
  if (number(value) == null) return;
  const last = series.at(-1);
  if (last?.ms === row.at) {
    last.value = value;
    last.seq = seq;
  } else series.push({ ms: row.at, time: clock(row.at), value, seq });
}

// The same local number can be commissioned again after equipment is sold.
// The last registry entry determines whether the port still exists.
function retiredPorts(ports) {
  const retired = new Map();
  for (const p of ports) {
    if (p.decommissioned_ts) retired.set(p.charge_point_id, p.decommissioned_ts);
    else retired.delete(p.charge_point_id);
  }
  return retired;
}

// Aggregate snapshots per physical device, never sum successive reports
// from the same meter. A stop or fault clears its last reported power.
function ocppSummary(rows, ports) {
  const states = new Map(ports.map(p => [p.charge_point_id, "Unknown"]));
  const loads = new Map();
  const power = [], starts = [], faults = [], active = [];
  let transactions = 0;
  for (const r of rows) {
    if (!r.charger || r.request) continue;
    if (!states.has(r.charger)) states.set(r.charger, "Unknown");
    if (beginsTransaction(r)) {
      sample(starts, r, ++transactions);
      states.set(r.charger, "Charging");
    }
    // OCPP 2.0.1 keeps the connector Occupied throughout a transaction.
    // The sampled power tells us when a suspended vehicle resumes charging.
    if (r.phase === "Updated" && r.power != null) states.set(r.charger, r.power > 0 ? "Charging" : "SuspendedEVSE");
    if (endsTransaction(r)) states.set(r.charger, "Finishing");
    if (r.action === "StatusNotification" && r.status === "Occupied" &&
        ["Charging", "SuspendedEVSE"].includes(states.get(r.charger))) continue;
    if (r.action === "StatusNotification" && r.status) {
      states.set(r.charger, r.status);
    }
    if (r.phase || ["StatusNotification", "StartTransaction", "StopTransaction"].includes(r.action)) {
      const current = [...states.values()];
      sample(active, r, current.filter(s => s === "Charging").length);
      sample(faults, r, current.filter(s => s === "Faulted").length);
    }
    if (r.power != null || endsTransaction(r) ||
        (r.action === "StatusNotification" && r.status !== "Charging")) {
      loads.set(r.charger, r.power ?? 0);
      sample(power, r, [...loads.values()].reduce((a, b) => a + b, 0));
    }
  }
  const retired = retiredPorts(ports);
  for (const id of retired.keys()) {
    states.delete(id);
    loads.delete(id);
  }
  const all = [...states.values()];
  const charging = all.filter(v => v === "Charging").length;
  if (retired.size) {
    const end = { at: Math.max(rows.at(-1)?.at || 0, ...[...retired.values()].map(Date.parse)) };
    if (Number.isFinite(end.at)) {
      sample(active, end, charging);
      sample(faults, end, all.filter(v => v === "Faulted").length);
      sample(power, end, [...loads.values()].reduce((a, b) => a + b, 0));
    }
  }
  return {
    stats: [
      { label: "Charging", value: charging + " / " + states.size, unit: "ports", series: active, step: true },
      { label: "Power", value: fmt(power.at(-1)?.value), unit: "kW", series: power },
      { label: "Starts", value: transactions, series: starts, step: true },
      { label: "Faulted", value: faults.at(-1)?.value ?? 0, series: faults, step: true, alert: !!faults.at(-1)?.value },
    ],
  };
}

// A signal trace belongs to one source and action. PRICE, for example, is
// used for both wholesale and retail events, with different effective times.
function signalSummary(rows, filter) {
  const series = new Map();
  const updates = [];
  let count = 0;
  for (const r of rows) {
    if (r.source !== filter.origin || r.action !== filter.signal) continue;
    sample(updates, r, ++count);
    for (const [key, raw] of Object.entries(r.values ?? {})) {
      const value = number(raw);
      if (value == null) continue;
      if (!series.has(key)) series.set(key, []);
      sample(series.get(key), r, value);
    }
  }
  const stats = [];
  for (const [key, points] of series) {
    const unit = adrUnit(key);
    const price = unit === "$/kWh";
    const step = price || key === "GHG" || key.endsWith("_SETPOINT");
    const last = points.at(-1);
    // A held value belongs to the event that announced it, even at the
    // right edge of the chart where a later meter report supplies the time.
    if ((price || key === "GHG") && rows.at(-1).ms > last.ms) sample(points, rows.at(-1), last.value, last.seq);
    const label = key === "PRICE" ? (filter.signal === "Price Signal" ? "Grid rate" : "Retail rate")
      : adrNames[key] || pretty(key);
    stats.push({ label, series: points, step, unit: price ? "/kWh" : unit,
      value: price ? money(last.value, "USD", 3) : fmt(last.value, 2),
      currency: price ? "USD" : undefined, digits: 3 });
    if (stats.length === 4) break;
  }
  if (stats.length < 4) stats.push({ label: "Updates", value: fmt(count), series: updates, step: true });
  return { stats };
}

function adrSummary(rows) {
  const latest = new Map();
  const grid = [], solar = [], battery = [], price = [];
  const update = (series, r, key, average = false) => {
    const v = number(r.values?.[key]);
    if (v == null) return;
    if (!latest.has(key)) latest.set(key, new Map());
    const sources = latest.get(key);
    sources.set(r.source, v);
    const sum = [...sources.values()].reduce((a, b) => a + b, 0);
    sample(series, r, sum / (average ? sources.size : 1));
  };
  for (const r of rows) {
    if (r.action === "Grid Telemetry") update(grid, r, "NET_IMPORT_KW");
    if (r.action === "Report") update(grid, r, "DEMAND");
    if (r.action === "Solar Telemetry") update(solar, r, "GENERATION_KW");
    if (r.action === "BESS Telemetry") update(battery, r, "SOC_PERCENT", true);
    if (r.action === "Price Signal") update(price, r, "PRICE", true);
  }
  // The last announced price stays in force until the next event.
  if (price.length && rows.at(-1).ms > price.at(-1).ms) sample(price, rows.at(-1), price.at(-1).value, price.at(-1).seq);
  return {
    stats: [
      { label: "Grid import", value: fmt(grid.at(-1)?.value), unit: "kW", series: grid },
      { label: "Solar", value: fmt(solar.at(-1)?.value), unit: "kW", series: solar },
      { label: latest.get("SOC_PERCENT")?.size > 1 ? "Mean charge" : "Battery",
        value: fmt(battery.at(-1)?.value), unit: "%", series: battery },
      { label: latest.get("PRICE")?.size > 1 ? "Mean rate" : "Grid rate",
        value: money(price.at(-1)?.value, "USD", 3), unit: "/kWh", series: price, step: true, currency: "USD", digits: 3 },
    ],
  };
}

function ocpiSummary(rows) {
  const sessions = new Map();
  const closed = new Set();
  const energy = [], settled = [], active = [], billing = [];
  let kwh = 0, billed = 0, currency;
  for (const r of rows) {
    if (!r.session || closed.has(r.session)) continue;
    const prior = sessions.get(r.session) ?? 0;
    if (r.energy != null) {
      kwh += r.energy - prior; // Session PATCH is a running total.
      sample(energy, r, kwh);
    }
    if (r.group === "CDR" || r.action === "CDR POST") {
      closed.add(r.session);
      sessions.delete(r.session);
      sample(settled, r, closed.size);
      if (r.cost != null) {
        currency ??= r.currency;
        if (currency !== r.currency) currency = "mixed";
        billed += r.cost;
        sample(billing, r, billed);
      }
    } else if (r.group === "Session") {
      sessions.set(r.session, r.energy ?? prior);
    }
    sample(active, r, sessions.size);
  }
  return {
    stats: [
      { label: "Active", value: sessions.size, series: active, step: true },
      { label: "Energy", value: fmt(kwh, 2), unit: "kWh", series: energy },
      { label: "CDRs", value: closed.size, series: settled, step: true },
      { label: "Billed", value: currency === "mixed" ? "Mixed" : money(billed, currency),
        currency: currency || "USD", series: currency === "mixed" ? [] : billing, step: true },
    ],
  };
}

// Drilling into one visit makes its measurements available as chart choices.
// Subtract the initial register for a transaction's delivered energy.
function visitSummary(kind, rows) {
  const energy = [], power = [], charge = [], current = [], duration = [], cost = [];
  let start, currency, closed;
  for (const r of rows) {
    if (r.request) continue;
    if (r.action === "StartTransaction") start = r.register;
    if (r.phase === "Started") start = r.energy;
    const end = endsTransaction(r) || r.group === "CDR";
    if (end) closed = true;
    if (kind === "ocpp") {
      const value = r.energy ?? r.register;
      if (value != null) sample(energy, r, value - (start ?? 0));
    } else {
      sample(energy, r, r.energy);
      if (r.hours != null) sample(duration, r, r.hours * 60);
      if (r.cost != null) currency = r.currency;
      sample(cost, r, r.cost);
    }
    sample(power, r, end ? 0 : r.power);
    sample(charge, r, r.soc);
    sample(current, r, end ? 0 : r.amps);
  }
  const metric = (label, unit, series) => ({ label, unit, value: fmt(series.at(-1)?.value, 2), series });
  const kwh = metric(kind === "ocpp" && start == null ? "Register" : "Energy", "kWh", energy);
  const kw = metric("Power", "kW", power);
  return { stats: kind === "ocpp"
    ? [kwh, kw, metric("Vehicle", "%", charge), metric("Current", "A", current)]
    : [metric("Duration", "min", duration), kwh, kw,
      { label: closed ? "Billed" : "Running cost", value: money(cost.at(-1)?.value, currency),
        currency: currency || "USD", series: cost },
      ...(charge.length ? [metric("Vehicle", "%", charge)] : [])] };
}

// Put the rows an offline charger sent late back to when they happened. All
// others stay in the order they arrived, even where two clocks disagree.
function chronological(rows) {
  if (!rows.some(row => row.at < row.ms)) return rows;
  let latest = 0;
  const place = new Map(rows.map(row =>
    [row, row.at < row.ms ? row.at : (latest = Math.max(latest, row.ms || 0))]));
  return [...rows].sort((a, b) => place.get(a) - place.get(b));
}

export function summarize(kind, rows, ports = [], filter = {}) {
  const { scope, session, transaction } = filter;
  let selected = scope || session || transaction != null || filter.period
    ? rows.filter(row => matchesVisit(row, filter))
    : rows;
  if (kind === "ocpp") selected = chronological(selected);
  if (kind === "openadr") return filter.signal ? signalSummary(selected, filter) : adrSummary(selected);
  if (transaction != null || session) return visitSummary(kind, selected);
  if (kind === "ocpi") return ocpiSummary(selected);
  return ocppSummary(selected, ports.filter(p => !scope || p.charge_point_id === scope));
}

// Build a compact alternative to the chronological stream. Keep the original
// row as the drill-down target so every value leads back to a real frame.
export function latestRows(kind, rows, ports = []) {
  const latest = new Map();
  for (const row of rows) {
    if (row.request) continue;
    if (kind === "ocpp" && row.charger) {
      const prior = latest.get(row.charger);
      if (prior && ["Heartbeat", "BootNotification"].includes(row.action)) continue;
      latest.set(row.charger, row);
    } else if (kind === "openadr" && ["Event", "Report"].includes(row.group)) {
      latest.set(JSON.stringify([row.source, row.action]), row);
    } else if (kind === "ocpi" && row.session && row.group !== "Command") {
      latest.set(row.session, row);
    }
  }
  if (kind === "ocpp") for (const id of retiredPorts(ports).keys()) latest.delete(id);
  return [...latest.values()].sort((a, b) => b.seq - a.seq);
}

export function latestCells(row) {
  if (row.kind === "ocpp") {
    const status = row.status || row.phase || (row.action === "MeterValues" ? "Charging" : row.action);
    const reading = row.note === status ? measure(row.register, "kWh", 2) : row.note;
    return [row.charger, status, row.time, reading];
  }
  if (row.kind === "ocpi") {
    const state = row.group !== "CDR" && row.action !== "CDR POST" ? "Active" : row.cost === 0 ? "No charge" : "Closed";
    const values = join(measure(row.energy, "kWh", 2), row.cost == null ? "" : money(row.cost, row.currency));
    return [row.session, state, row.charger, values];
  }
  return [row.time, row.action, row.source, row.note];
}

// Translate the selected frame on demand. Only wire data is copied/exported.
const explanations = {
  BootNotification: "The charge point identifies its model and firmware to the charging management system.",
  StatusNotification: "The charger reports connector availability and any error that can prevent a visit.",
  Heartbeat: "The station checks in. Its management system returns the current time.",
  MeterValues: "Outlet readings for this transaction. Energy is the running meter reading, while power is instantaneous.",
  StartTransaction: "The driver begins a charging transaction. The confirmation assigns its transaction ID.",
  StopTransaction: "The station reports its final meter reading and the reason charging ended.",
  SetChargingProfile: "A charging schedule limits the current or power that this connector can use.",
  "Price Signal": "The grid operator publishes the cost of importing electricity at the station.",
  "Solar Export Price": "The grid operator announces the rate paid for energy exported to the grid.",
  "Customer Price Signal": "This is the station’s retail price to the driver.",
  "Grid Telemetry": "Grid import is the station’s demand after local generation and storage. The utility tracks the day’s highest 15-minute average for demand charges.",
  "Program Register": "The grid operator publishes the program that devices at this site participate in.",
  "Solar VEN Register": "The solar controller registers as a virtual end node (VEN) so it can receive grid signals.",
  "BESS VEN Register": "The battery controller registers as a virtual end node (VEN) and declares its operating limits.",
  "Resource Register": "A controller describes the capacity and limits of the physical equipment it manages.",
  "Grid Alert": "The utility warns this site about a grid event. Check the priority and target before reading the values.",
  "Grid Event Start": "An active grid event changes how much the station earns by exporting power.",
  "Transformer Fire": "A transformer fault has reduced site capacity. Inspect the new import limit.",
  "Transformer Capacity Restored": "The station reports the grid capacity available after recovery.",
  "Solar Telemetry": "The solar array reports current output and cumulative generation.",
  "BESS Telemetry": "Storage reports its charge level, operating mode and power. Positive power means discharge.",
  "BESS Discharge Start": "The battery begins discharging. The event records its output and charge level at that moment.",
  "BESS Grid Export": "The battery offers power to the grid at the specified export price.",
  "Solar Export": "Surplus solar generation is available for export to the grid.",
  "BESS Export": "The battery can supply power to the grid after meeting local demand.",
  "Transformer Fire Capacity Loss": "The damaged transformer can no longer supply the station. The import limit drops to zero.",
  "Demand Limit": "The grid operator asks the targeted site to limit demand.",
  "BESS DR Response": "The battery reports its response to a dispatch instruction.",
  "BESS Dispatch": "The grid operator requests a battery power level and state of charge.",
  "Dispatch Setpoint": "The grid operator requests a battery output and charge level.",
  "GHG Signal": "Carbon intensity describes the emissions associated with each kWh of grid energy.",
  "Session PUT": "The operator opens a session with the driver’s authorization and the physical connector. Later ones replace its energy so far.",
  "Session PATCH": "This update replaces the session’s running energy and cost totals.",
  "CDR POST": "The final charge detail record (CDR) brings together the location, tariff, duration and cost.",
  "Location PUT": "The operator publishes a location, its charging equipment and the available connectors.",
  "EVSE Status": "A roaming partner can use this status to show whether the charging point is available.",
  "Tariff PUT": "The operator publishes its pricing terms to roaming partners.",
  "Tariff PUT (Fleet)": "The operator publishes the contracted energy rate for a fleet.",
  "START_SESSION POST": "A mobility provider requests a remote start at this location.",
  CommandResponse: "The operator acknowledges the remote start request and sets a timeout for the result.",
  "CommandResult POST": "The operator reports whether the requested start succeeded.",
  PhysicalDamage: "The operator reported physical damage at this location. Check the chargers’ status messages for the affected equipment.",
  CyberAttack: "The station reported an incident. Compare charger status and grid alerts at the same site.",
  CyberAttackMitigated: "The station reports that the incident was contained.",
};

export function inspect(row, ports = [], ocpi = []) {
  const obj = parseMessage(row.entry);
  const fields = [];
  const field = (label, value) => { if (present(value)) fields.push([label, String(value)]); };
  const body = obj && typeof obj === "object" ? obj : {};
  let site = row.site;
  let tariff;
  if (row.kind === "ocpp") {
    const frame = list(obj);
    const payload = (frame[0] === 3 ? frame[2] : frame[3]) || {};
    const port = ports.findLast(p => p.charge_point_id === row.charger &&
      (!p.commissioned_ts || Date.parse(p.commissioned_ts) <= row.at));
    site = port?.location_id ?? site;
    field("Charge point", row.charger);
    field("Site", site);
    field("Retired", port?.decommissioned_ts);
    field("Rated power", measure(port?.max_power_kw, "kW", 2));
    field("Connector", join(port?.connector_type,
      payload.connectorId != null ? "#" + payload.connectorId : null));
    field("Transaction", transactionId(row));
    field("Status", row.status);
    field("Error", payload.errorCode ?? payload.error_code);
    field("Description", payload.info);
    field("Code system", payload.vendorId ?? payload.vendor_id);
    field("Vendor code", payload.vendorErrorCode ?? payload.vendor_error_code);
    field("Power", measure(row.power, "kW", 2));
    field("Energy", measure(row.energy, "kWh", 3));
    if (row.action === "StatusNotification") field("Last register", measure(row.register, "kWh", 3));
    field("Voltage", measure(row.voltage, "V"));
    field("Current", measure(row.amps, "A"));
    field("Vehicle charge", measure(row.soc, "%"));
    field("Model", payload.chargePointModel);
    field("Firmware", payload.firmwareVersion);
    field("Driver tag", payload.idTag ?? payload.idToken?.idToken ?? row.entry.driver_token);
    field("Meter start", measure(payload.meterStart, "Wh"));
    field("Meter stop", measure(payload.meterStop, "Wh"));
    field("Stop reason", payload.transactionInfo?.stoppedReason ?? payload.reason);
    field("Message ID", frame[1]);
    field("Reply", row.reply?.note);
  } else if (row.kind === "openadr") {
    field("Source", row.source);
    field("Program", body.programLongName || body.programID || body.programName);
    field("Event", body.eventName);
    field("Report", body.reportName);
    field("Target", list(body.targets).flatMap(target => typeof target === "string" ? [target] : list(target?.values)).join(", "));
    field("Priority", body.priority);
    field("Duration", body.intervalPeriod?.duration);
    field("Starts", body.intervalPeriod?.start);
    for (const r of adrReadings(body)) field(r.label, r.text);
  } else {
    field("Party", row.party);
    field("Location", body.cdr_location?.name || body.cdr_location?.id || body.location_id || body.name || site);
    field("Incident", body.attack_type);
    field("Mitigation", body.mitigation);
    field("EVSE", row.charger);
    field("Session", row.session);
    field("Record", row.group === "CDR" ? body.id : null);
    field("Provider", body.cdr_token?.party_id);
    field("Driver token", body.cdr_token?.uid || body.token?.uid);
    field("Authorization", body.auth_method);
    field("Status", row.status);
    field("Start", body.start_date_time);
    field("End", body.end_date_time);
    field("Energy", measure(row.energy, "kWh", 3));
    field("Vehicle charge", measure(row.soc, "%"));
    field("Cost before tax", row.cost == null ? null : money(row.cost, row.currency));
    if (row.group === "CDR" && row.energy > 0) {
      if (row.cost === 0) field("Settlement", "Energy delivered without a charge");
      else if (row.cost > 0) field("Average rate", rate(row.cost / row.energy, row.currency));
    }
    field("Tariff", row.tariff);
    // Tariff IDs can be reused after a price change. Show the publication
    // available at the time of this message, never a later revision.
    if (row.session && row.tariff) {
      tariff = ocpi.findLast(r => r.group === "Tariff" && r.tariff === row.tariff && r.seq < row.seq);
    }
    const terms = tariff ? parseMessage(tariff.entry) : body;
    if (tariff) field("Published", tariff.entry.timestamp);
    for (const plan of list(terms.elements)) {
      const window = plan?.restrictions;
      const period = window?.start_time && window.end_time ? window.start_time + "–" + window.end_time : "";
      for (const c of list(plan?.price_components)) {
        if (!c?.type || c.price == null) continue;
        const suffix = { MAX_POWER: "/kW", TIME: "/h", PARKING_TIME: "/h" }[c.type] ?? "";
        const price = c.type === "ENERGY" ? rate(c.price, terms.currency) : money(c.price, terms.currency) + suffix;
        field(c.type === "ENERGY" ? "Energy rate" : pretty(c.type), join(price, period));
      }
    }
    field("Duration", row.hours == null ? null : measure(row.hours * 60, "min"));
    field("Power", measure(row.power, "kW"));
    for (const evse of list(body.evses)) {
      for (const plug of list(evse?.connectors)) field(evse.uid, join(plug?.standard, plug?.power_type));
    }
  }
  return { fields, site, tariff, text: Object.hasOwn(explanations, row.action) ? explanations[row.action] : row.note };
}
