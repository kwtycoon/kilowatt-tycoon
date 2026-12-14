// Load the query engine only on request. Give each snapshot a private worker
// and release its WASM heap when done, even if a model or download fails.
import { csv, portColumns, protocols } from "./protocol_model.js";

// The bundled module avoids WebKit preloading the CDN's root-relative
// Arrow imports from the game origin. Keep jsDelivr as a fallback.
const engine = "@duckdb/duckdb-wasm@1.32.0";
const loadDuckDB = () => import("https://esm.sh/" + engine + "/es2022/duckdb-wasm.bundle.mjs")
  .catch(() => import("https://cdn.jsdelivr.net/npm/" + engine + "/+esm"));

async function sql(name) {
  const response = await fetch(new URL("../analytics/" + name + ".sql", import.meta.url));
  if (!response.ok) throw Error(`Couldn’t load ${name}.sql (HTTP ${response.status})`);
  return response.text();
}

async function snapshot(messages, ports, run) {
  if (!messages?.length) throw Error("There are no OCPP messages in this snapshot.");
  const [duckdb, adapter] = await Promise.all([loadDuckDB(), sql("game")]);
  const bundle = await duckdb.selectBundle(duckdb.getJsDelivrBundles());
  const worker = await duckdb.createWorker(bundle.mainWorker);
  const db = new duckdb.AsyncDuckDB(new duckdb.ConsoleLogger(duckdb.LogLevel.WARNING), worker);
  // A blocked blob worker can emit an error without rejecting instantiate().
  // Bound its lifetime so players can retry after a network or policy change.
  let timeout;
  const unavailable = new Promise((_, reject) => {
    worker.addEventListener("error", () => reject(Error("The browser blocked or stopped the DuckDB worker.")), { once: true });
    timeout = setTimeout(() => reject(Error("DuckDB didn’t finish within two minutes.")), 120000);
  });
  async function execute() {
    await db.instantiate(bundle.mainModule);
    await db.registerFileText("ocpp_messages.csv", csv(protocols.ocpp.columns, messages));
    await db.registerFileText("ocpp_ports.csv", csv(portColumns, ports || []));
    const conn = await db.connect();
    try {
      await conn.query(adapter);
      return await run(conn, db);
    } finally {
      await conn.close();
    }
  }
  try {
    return await Promise.race([execute(), unavailable]);
  } finally {
    clearTimeout(timeout);
    await db.terminate();
  }
}

// Arrow returns 64-bit integers as BigInt, including epoch milliseconds.
async function query(conn, statement) {
  return (await conn.query(statement)).toArray().map(row => {
    const data = row.toJSON();
    for (const key in data) if (typeof data[key] === "bigint") data[key] = Number(data[key]);
    return data;
  });
}

const percent = (n, total) => total ? (100 * n / total).toFixed(1) + "%" : "N/A";

async function analyze(conn) {
  const [models, report] = await Promise.all([sql("kwwhat"), sql("report")]);
  const revision = models.match(/github\.com\/appspace\/kwwhat\/commit\/([a-f0-9]{40})/)?.[1];
  await conn.query(models);
  await conn.query(report);
  const [metrics] = await query(conn, `
    SELECT (SELECT count(*) FROM int_transactions) AS transactions,
           (SELECT count(*) FROM int_status_changes) AS statusChanges,
           (SELECT count(*) FROM raw.ocpp_logs) AS messagesAnalyzed,
           (SELECT epoch_ms(min(ingested_timestamp)) FROM stg_ocpp_logs) AS firstMs,
           (SELECT epoch_ms(max(ingested_timestamp)) FROM stg_ocpp_logs) AS lastMs,
           count(*) FILTER (WHERE completed) AS attemptTotal,
           count(*) FILTER (WHERE completed AND is_successful) AS attemptSuccess
    FROM kw_attempts`);
  if (!metrics.messagesAnalyzed) throw Error("No valid OCPP messages were found.");
  metrics.revision = revision;
  metrics.ports = await query(conn, "SELECT * FROM kw_ports ORDER BY site, charger, port");
  metrics.visits = await query(conn, "SELECT * FROM kw_visits ORDER BY start_ms DESC, charger, txn");
  metrics.outages = await query(conn, `
    SELECT * EXCLUDE (start_ms, end_ms), start_ms AS "start", end_ms AS "end"
    FROM kw_outages ORDER BY minutes DESC, start_ms, charger`);
  metrics.downtime = await query(conn, `
    SELECT type, sum(minutes) AS minutes, count(*) AS incidents FROM kw_outages GROUP BY type ORDER BY type`);
  metrics.portsCount = metrics.ports.length;
  metrics.visitTotal = metrics.visits.filter(v => v.outcome !== "active").length;
  metrics.visitSuccess = metrics.visits.filter(v => v.outcome === "first" || v.outcome === "retry").length;
  metrics.visitSuccessRate = percent(metrics.visitSuccess, metrics.visitTotal);
  metrics.attemptSuccessRate = percent(metrics.attemptSuccess, metrics.attemptTotal);
  return metrics;
}

window.kwwhatAnalyze = async function (messages, ports) {
  try {
    const metrics = await snapshot(messages, ports, analyze);
    metrics.skipped = messages.length - metrics.messagesAnalyzed;
    return { ok: true, metrics };
  } catch (error) {
    return { ok: false, error: error.message || String(error) };
  }
};

// Match the filenames and column order consumed by kwwhat's DuckDB demo.
// Only fixed filenames and queries reach SQL. Message text is input data.
window.kwwhatExport = (messages, ports) => snapshot(messages, ports, async (conn, db) => {
  const { zipSync } = await import("https://cdn.jsdelivr.net/npm/fflate@0.8.2/+esm");
  const files = {};
  for (const table of ["ocpp_logs", "chargers", "ports", "connectors"]) {
    const name = table === "ocpp_logs" ? "ocpp_1_6_synthetic_logs_14d.csv" : table + ".csv";
    await conn.query(`COPY raw.${table} TO '${name}' (FORMAT CSV, HEADER TRUE)`);
    files[name] = await db.copyFileToBuffer(name);
  }
  return new Blob([zipSync(files, { level: 1 })], { type: "application/zip" });
});
