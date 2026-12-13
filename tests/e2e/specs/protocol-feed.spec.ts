import { expect, test, type Page } from "@playwright/test";

// Exercise the shipped assets with known wire frames. The gameplay suite covers
// the WASM producer. This fixture doesn't need to start a GPU for each case.
const stamp = (minute: number) => `2026-01-01T10:${String(minute).padStart(2, "0")}:00Z`;
const frame = (id: string, minute: number, wire: unknown[]) => ({
  id, timestamp: stamp(minute), action: wire[0] === 2 ? wire[2] : "", msg: JSON.stringify(wire),
});
const port = { charge_point_id: "chg_01", location_id: "site-1", port_id: 1, connector_id: 1, connector_type: "CCS" };
const call = frame("chg_01", 1, [2, "id-1", "StartTransaction", { idTag: "VID:car-1", meterStart: 2000 }]);
const reply = frame("chg_01", 1, [3, "id-1", { transactionId: 73, idTagInfo: { status: "Accepted" } }]);
const meter = frame("chg_01", 2, [2, "m", "MeterValues", {
  transactionId: 73, meterValue: [{ sampledValue: [
    { value: "10500", unit: "W", measurand: "Power.Active.Import" },
    { value: "3210", unit: "Wh", measurand: "Energy.Active.Import.Register" },
  ] }],
}]);
const stop = frame("chg_01", 4, [2, "end", "StopTransaction", { transactionId: 73, meterStop: 6000, reason: "Local" }]);
const grid = (minute: number, site: number, power: number) => ({
  timestamp: stamp(minute), action: "Grid Telemetry", ven_id: "grid-site-" + site, message_type: "Report",
  msg: JSON.stringify({ resources: [{ resourceName: "grid-meter", intervals: [
    { payloads: [{ type: "NET_IMPORT_KW", values: [power] }, { type: "EXPORT_KW", values: [0] }] },
  ] }] }),
});
const ocpi = (action: string, minute: number, data: object, session_id?: string) => ({
  timestamp: stamp(minute), party_id: "KWT", object_type: action.split(" ")[0], action, session_id, msg: JSON.stringify(data),
});
const session = "SES-00003";
const visits = [
  ocpi("Session PUT", 1, { id: session, evse_uid: "chg_01", cdr_token: { uid: "car-1" }, location_id: "LOC-site-1", kwh: 0 }),
  ocpi("Session PATCH", 2, { kwh: 1.21 }, session),
  ocpi("Session PATCH", 3, { kwh: 2.75 }, session),
  ocpi("Session PUT", 3, { id: "SES-00004", evse_uid: "chg_02", kwh: 1 }),
  ocpi("CDR POST", 4, { id: "CDR-3", session_id: session, cdr_location: { evse_uid: "chg_01", id: "LOC-site-1" },
    total_energy: 4, total_time: 0.05, total_cost: { before_taxes: 1.8 } }),
];

const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true });
const rows = (page: Page) => page.locator(".pf-events .pf-row");
const stats = (page: Page) => page.locator(".pf-stats strong");

async function send(page: Page, protocol: string, records: unknown[]) {
  await page.evaluate(({ protocol, records }) => {
    (window as any)[`__kwtycoon_${protocol}_feed`] = records;
  }, { protocol, records });
  await page.waitForFunction(id => (window as any)[`__kwtycoon_${id}_feed`] === null, protocol);
}

// The feed must offer analysis before its first request for the module.
// Provide the report at that boundary without downloading DuckDB in CI.
async function mockReport(page: Page, metrics: object) {
  await expect(button(page, "Analyze OCPP reliability with kwwhat")).toBeEnabled();
  await page.route("**/assets/js/kwwhat_analyze.js", route => route.fulfill({
    contentType: "text/javascript",
    body: `export async function analyzeOcpp() {
      window.analyses = (window.analyses || 0) + 1;
      return ${JSON.stringify({ ok: true, metrics })};
    }`,
  }));
}

async function download(page: Page, label: string) {
  await button(page, "Export").click();
  const [file] = await Promise.all([page.waitForEvent("download"), button(page, label).click()]);
  const stream = await file.createReadStream();
  let content = "";
  for await (const chunk of stream) content += chunk.toString();
  return { name: file.suggestedFilename(), content };
}

test.beforeEach(async ({ page }, info) => {
  test.skip(!["iphone-14-landscape", "desktop-chromium"].includes(info.project.name));
  await page.route("**/protocol-test", route => route.fulfill({
    contentType: "text/html",
    body: `<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
      <link rel="stylesheet" href="/assets/css/protocol_feed.css">
      <script type="module" src="/assets/js/protocol_feed.js"></script>
      <body class="game-mode"><canvas tabindex="0"></canvas></body>`,
  }));
  await page.goto("/protocol-test");
  await page.evaluate(p => { (window as any).__kwtycoon_ocpp_ports = [p]; }, port);
  await page.keyboard.press("F2");
  await expect(page.locator("#protocol-feed")).toBeVisible();
});

test("OCPP pairs interleaved calls by charger, including errors, and exports original frames", async ({ page }) => {
  const other = frame("chg_02", 1, [2, "id-1", "Heartbeat", {}]);
  const error = frame("chg_02", 2, [4, "id-1", "InternalError", '<img src=x onerror="alert(1)">', {}]);
  await send(page, "ocpp", [call, other, reply, error, meter]);
  await expect(rows(page)).toHaveCount(3);
  await expect(rows(page).first()).toContainText("10.5 kW · 3.21 kWh");
  await page.locator(".pf-group").selectOption("Issues");
  await expect(rows(page)).toHaveCount(1);
  await rows(page).first().click();
  await expect(page.locator(".pf-detail")).toContainText("Call error");
  await expect(page.locator(".pf-detail")).toContainText("InternalError");
  await expect(page.locator(".pf-detail img")).toHaveCount(0);
  await page.keyboard.press("Escape");
  const json = await download(page, "Matching messages · JSONL");
  expect(json.name).toBe("ocpp_filtered.jsonl");
  expect(json.content.split("\n").map(line => JSON.parse(line))).toEqual([other, error]);
  const ports = await download(page, "Port registry · CSV");
  expect(ports.content).toContain("chg_01,site-1,1,1,CCS,,");
  await page.locator(".pf-group").selectOption("");
  await page.keyboard.press("/");
  await page.keyboard.type("StartTransaction accepted");
  await expect(rows(page)).toHaveCount(1);
  const csv = await download(page, "Matching messages · CSV");
  expect(csv.content.split("\r\n")).toHaveLength(3);
  expect(csv.content).toContain('""transactionId"":73');
  await button(page, "Close nerd curtain").click();
  await expect(page.locator("canvas")).toBeFocused();
});

test("an OCPI damage report opens only the affected site's chargers and their fault details", async ({ page }) => {
  const second = { ...port, charge_point_id: "s2-chg_01", location_id: "site-2" };
  await page.evaluate(ports => { (window as any).__kwtycoon_ocpp_ports = ports; }, [port, second]);
  await send(page, "ocpp", [call, frame(second.charge_point_id, 3, [2, "fault", "StatusNotification", {
    connectorId: 1, status: "Faulted", errorCode: "OtherError", info: "Damaged cable", vendorErrorCode: "CableCut",
  }])]);
  await send(page, "ocpi", [visits[0], ocpi("EVSE Status", 3, {
    evse_uid: second.charge_point_id, location_id: "LOC-site-2", status: "OUT_OF_ORDER",
  }), {
    ...ocpi("PhysicalDamage", 3, { site_id: "SiteId(2)", attack_type: "CableCut" }), object_type: "Incident",
  }]);
  await button(page, "OCPI").click();
  await page.locator(".pf-group").selectOption("Issues");
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page)).toContainText(["CableCut", "OUT_OF_ORDER"]);
  await rows(page).first().click();
  await expect(button(page, "OpenADR · site-2")).toBeVisible();
  await expect(button(page, "OCPP · chg_01")).toHaveCount(0);
  await button(page, "OCPP · s2-chg_01").click();
  await expect(rows(page)).toHaveCount(1);
  await rows(page).first().click();
  await expect(page.locator(".pf-detail")).toContainText("Damaged cable");
  await expect(page.locator(".pf-detail")).toContainText("Vendor code");
});

test("OCPP still exports CSV when the analytics engine is offline", async ({ page }) => {
  const blocked: string[] = [];
  const origin = new URL(page.url()).origin;
  await page.route(url => url.origin !== origin, route => {
    blocked.push(route.request().url());
    return route.abort();
  });
  await send(page, "ocpp", [call, reply]);
  const analyze = button(page, "Analyze OCPP reliability with kwwhat");
  const [script] = await Promise.all([
    page.waitForResponse("**/assets/js/kwwhat_analyze.js"),
    analyze.click(),
  ]);
  expect(script.ok()).toBe(true);
  await expect(button(page, "Try again")).toBeVisible();
  expect(blocked.some(url => url.includes("duckdb-wasm"))).toBe(true);
  await page.keyboard.press("Escape");
  await button(page, "Export").click();
  await Promise.all([
    page.waitForRequest("**/assets/analytics/game.sql"),
    button(page, "kwwhat inputs · ZIP").click(),
  ]);
  await expect(page.locator(".pf-notice")).toContainText("Couldn’t build the ZIP");
  await expect(analyze).toBeEnabled();
  const csv = await download(page, "Matching messages · CSV");
  expect(csv.content).toContain("StartTransaction");
  expect(csv.content).toContain('""transactionId"":73');
});

test("reliability links open the fault and the last call before a gap", async ({ page }) => {
  const fault = frame("chg_01", 5, [2, "fault", "StatusNotification", {
    status: "Faulted", errorCode: "ReaderFailure", info: "Payment error",
  }]);
  const beat = frame("chg_02", 2, [2, "gap", "Heartbeat", {}]);
  await send(page, "ocpp", [call, reply, beat, meter, stop, fault]);
  const outages = [
    { type: "FAULTED", charger: fault.id, start: Date.parse(fault.timestamp), minutes: 75 },
    { type: "OFFLINE", charger: beat.id, start: Date.parse(beat.timestamp), minutes: 13 },
  ];
  await mockReport(page, {
    messagesAnalyzed: 6, portsCount: 2, attemptTotal: 1, attemptSuccess: 1, attemptSuccessRate: "100%",
    visitTotal: 1, visitSuccess: 1, visitSuccessRate: "100%", transactions: 1, statusChanges: 1,
    firstMs: outages[1].start, lastMs: outages[0].start, visits: [],
    ports: outages.map(o => ({ site: "site-1", charger: o.charger, kw: 11.5,
      minutes: 100, uptime: 100 - o.minutes, downtime: o.minutes, capacity_kwh: 19.167 })),
    downtime: outages.map(o => ({ type: o.type, minutes: o.minutes, incidents: 1 })), outages,
  });
  const analyze = button(page, "Analyze OCPP reliability with kwwhat");
  await analyze.click();
  await expect(page.locator(".pf-detail")).toContainText("75 min · 1 incident");
  await page.locator(".pf-outages button").filter({ hasText: fault.id }).click();
  await expect(page.locator(".pf-detail h3")).toHaveText("StatusNotification");
  await expect(page.locator(".pf-detail")).toContainText("Payment error");
  await page.keyboard.press("Escape");
  await analyze.click();
  await page.locator(".pf-outages button").filter({ hasText: beat.id }).click();
  await expect(page.locator(".pf-detail h3")).toHaveText("Heartbeat");
  await expect(page.locator(".pf-detail time")).toContainText("10:02:00");
});

test("kwwhat weights uptime and links a filtered visit back to its frozen transaction", async ({ page }) => {
  await send(page, "ocpp", [call, reply, meter, stop]);
  await send(page, "ocpi", [ocpi("Location PUT", 0, { id: "LOC-site-1", name: "First Street" }), ...visits]);
  const start = Date.parse(call.timestamp);
  const end = Date.parse(stop.timestamp);
  const ok = { site: "site-1", charger: "chg_01", txn: "73", kwh: 4, start_ms: start, end_ms: end,
    outcome: "retry", attempts: 2 };
  await mockReport(page, {
    firstMs: start, lastMs: end + 86400000, messagesAnalyzed: 4, transactions: 1, statusChanges: 0,
    attemptTotal: 3, attemptSuccess: 1, attemptSuccessRate: "33.3%", outages: [],
    visits: [ok, { ...ok, kwh: 0, txn: null, end_ms: end + 86400000, outcome: "failed", attempts: 1 },
      { ...ok, site: "site-2", end_ms: null, outcome: "active", attempts: 1 }],
    ports: [
      { site: "site-1", charger: "chg_01", kw: 12, minutes: 90, uptime: 90, downtime: 0, capacity_kwh: 18 },
      { site: "site-2", charger: "s2-chg_01", kw: 11.5, minutes: 30, uptime: 0, downtime: 30, capacity_kwh: 5.75 },
    ],
  });
  await button(page, "Analyze OCPP reliability with kwwhat").click();
  const totals = page.locator(".kw-tiles strong");
  await expect(totals).toHaveText(["50%", "75%", "4 kWh", "16.8%"]);
  await expect(page.locator(".kw-ports button").first()).toContainText("11.5 kW");
  expect(await page.locator(".kw-ports button").first().evaluate(row => {
    const rating = row.querySelector("span:last-of-type")!;
    return rating.scrollWidth <= rating.clientWidth && row.scrollWidth <= row.clientWidth &&
      Math.abs(row.firstElementChild!.getBoundingClientRect().y - rating.getBoundingClientRect().y) < 5;
  })).toBe(true);
  await page.getByLabel("Report site").selectOption({ label: "First Street" });
  await expect(totals).toHaveText(["50%", "100%", "4 kWh", "22.2%"]);
  await page.getByLabel("Visit end date").selectOption("2026-01-01");
  await button(page, "After retries 1").click();
  await expect(page.locator(".kw-visit")).toHaveCount(1);
  await page.locator(".kw-visit").click();
  await expect(page.locator(".pf-detail h3")).toHaveText("StopTransaction");
  await expect(button(page, "Trace " + session)).toBeVisible();
  await button(page, "Return to kwwhat overview").click();
  await expect(page.getByLabel("Report site")).toHaveValue("site-1");
  await expect(button(page, "After retries 1")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).analyses)).toBe(1);
  await button(page, "Resume live feed").click();
  await expect(page.locator(".pf-report")).toHaveCount(0);
});

test("sales remove a port from live counts without erasing its history", async ({ page }) => {
  const next = { ...port, charge_point_id: "s2-chg_01", location_id: "site-2" };
  await page.evaluate(registry => { (window as any).__kwtycoon_ocpp_ports = registry; }, [port, next]);
  await send(page, "ocpp", [
    frame(port.charge_point_id, 1, [2, "boot", "StatusNotification", { status: "Available" }]),
    frame(next.charge_point_id, 2, [2, "boot", "StatusNotification", { status: "Faulted" }]),
  ]);
  await button(page, "Chargers").click();
  await expect(rows(page)).toHaveCount(2);
  await expect(stats(page).first()).toHaveText("0 / 2");
  await expect(stats(page).last()).toHaveText("1");
  await page.evaluate(registry => { (window as any).__kwtycoon_ocpp_ports = registry; },
    [port, { ...next, decommissioned_ts: stamp(4) }]);
  await expect(rows(page)).toHaveCount(1);
  await expect(stats(page).first()).toHaveText("0 / 1");
  await expect(stats(page).last()).toHaveText("0");
  await button(page, "Messages").click();
  await rows(page).filter({ hasText: next.charge_point_id }).click();
  await expect(page.locator(".pf-detail")).toContainText(stamp(4));
  await expect(button(page, "OpenADR · site-2")).toBeVisible();
});

test("OpenADR totals use the latest reading per site, with signal history and a stable pause", async ({ page }) => {
  await button(page, "OpenADR").click();
  await send(page, "openadr", [grid(1, 1, 30), grid(2, 2, 4), grid(3, 1, 12), {
    timestamp: stamp(3), ven_id: "grid-site-1", message_type: "Event", action: "Price Signal",
    msg: JSON.stringify({ eventName: "TOU-Peak", intervals: [{ payloads: [{ type: "PRICE", values: [0.22] }] }] }),
  }]);
  await expect(stats(page)).toHaveText(["16", "—", "—", "$0.220"]);
  await expect(page.locator(".pf-axis")).toContainText("Peak 34 kW");
  await button(page, "Signals").click();
  await expect(rows(page)).toHaveCount(3);
  await page.locator(".pf-scope").selectOption("site-1");
  await expect(stats(page).first()).toHaveText("12");
  await rows(page).filter({ hasText: "Grid Telemetry" }).click();
  await expect(page.locator(".pf-detail")).toContainText("grid-meter · Grid import");
  await button(page, "Signal history").click();
  await expect(rows(page)).toHaveCount(2);
  await send(page, "openadr", [grid(4, 1, 8)]);
  await expect(button(page, "Resume live feed")).toContainText("Resume · 1");
  await expect(stats(page).first()).toHaveText("12");
  await button(page, "Resume live feed").click();
  await expect(stats(page).first()).toHaveText("8");
  await expect(rows(page)).toHaveCount(3);
});

test("a visit shows the car's battery in OCPP and OCPI", async ({ page }) => {
  const battery = (minute: number, soc: number) => frame("chg_01", minute, [2, "soc-" + minute, "MeterValues", {
    transactionId: 73, meterValue: [{ sampledValue: [
      { value: String(2000 + minute * 100), unit: "Wh", measurand: "Energy.Active.Import.Register" },
      { value: String(soc), unit: "Percent", measurand: "SoC", location: "EV" },
    ] }],
  }]);
  await send(page, "ocpp", [call, reply, battery(2, 41), battery(3, 43)]);
  const live = (action: string, minute: number, soc: number) => ocpi(action, minute, {
    id: session, evse_uid: "chg_01", cdr_token: { uid: "car-1" }, location_id: "LOC-site-1", kwh: minute / 10, status: "ACTIVE",
    charging_periods: [{ start_date_time: stamp(1), dimensions: [
      { type: "ENERGY", volume: minute / 10 }, { type: "POWER", volume: 6 }, { type: "STATE_OF_CHARGE", volume: soc },
    ] }],
  }, session);
  await send(page, "ocpi", [live("Session PUT", 1, 41), live("Session PATCH", 3, 43)]);
  await button(page, "OCPI").click();
  await button(page, "Sessions").click();
  await rows(page).first().click();
  await expect(page.locator(".pf-detail")).toContainText("43%");
  await button(page, "Trace " + session).click();
  await expect(stats(page).last()).toHaveText("43");
  await rows(page).first().click();
  await button(page, "OCPP · Txn 73").click();
  await expect(stats(page).nth(2)).toHaveText("43");
});

test("OCPI traces only one visit and opens its OCPP meter and OpenADR site", async ({ page }) => {
  await send(page, "ocpp", [call, reply, meter, stop, frame("chg_01", 5, [2, "h", "Heartbeat", {}])]);
  await send(page, "openadr", [grid(1, 1, 13), grid(2, 2, 6)]);
  await send(page, "ocpi", visits);
  await button(page, "OCPI").click();
  await expect(stats(page)).toHaveText(["1", "5", "1", "$1.80"]);
  await button(page, "Sessions").click();
  await expect(rows(page)).toHaveCount(2);
  await rows(page).filter({ hasText: session }).click();
  await expect(page.locator(".pf-check")).toContainText("Meter and receipt agree");
  await expect(page.locator(".pf-check .pf-check-line")).toContainText(["4 kWh", "4 kWh · $1.80", "13 kW"]);
  await button(page, "Trace " + session).click();
  await expect(stats(page)).toHaveText(["3", "4", "0", "$1.80"]);
  await expect(rows(page)).toHaveCount(4);
  await rows(page).first().click();
  await button(page, "OCPP · Txn 73").click();
  await expect(rows(page)).toHaveCount(3);
  await expect(page.locator(".pf-trace")).toContainText("Transaction · 73");
  await expect(stats(page).first()).toHaveText("4"); // 6000 - 2000 Wh
  await rows(page).filter({ hasText: "MeterValues" }).click();
  await expect(button(page, "Trace " + session)).toBeVisible();
  await button(page, "OpenADR · site-1").click();
  await expect(rows(page)).toHaveCount(1);
  await expect(stats(page).first()).toHaveText("13");
});

test("a charger that was offline reports its visit late, at the times it happened", async ({ page }) => {
  const late = ({ msg }: { msg: string }, minute: number) => {
    const wire = JSON.parse(msg);
    if (wire[2] === "MeterValues") wire[3].meterValue[0].timestamp = stamp(minute);
    else if (wire[0] === 2) wire[3].timestamp = stamp(minute);
    return frame("chg_01", 30, wire);
  };
  const other = { ...port, charge_point_id: "chg_02" };
  await page.evaluate(ports => { (window as any).__kwtycoon_ocpp_ports = ports; }, [port, other]);
  const power = (minute: number, watts: number) => frame("chg_02", minute, [2, "p" + minute, "MeterValues", {
    meterValue: [{ timestamp: stamp(minute), sampledValue: [{ value: String(watts), unit: "W", measurand: "Power.Active.Import" }] }],
  }]);
  await send(page, "ocpi", visits);
  await send(page, "ocpp", [
    power(0, 4000), power(20, 5000), late(call, 1), late(reply, 1), late(meter, 2), late(stop, 4),
    frame("chg_01", 30, [2, "s", "StatusNotification", { status: "Available", timestamp: stamp(30) }]),
  ]);

  // Both chargers drew power at 10:02, long before this report arrived.
  await expect(page.locator(".pf-axis")).toContainText("Peak 14.5 kW");
  await expect(page.locator(".pf-plot")).toHaveAttribute("aria-label", /10:00:00 to 10:30:00 UTC/);
  await expect(rows(page).filter({ hasText: "MeterValues" }).first()).toContainText("10:30:00");
  await rows(page).filter({ hasText: "StopTransaction" }).click();
  await expect(page.locator(".pf-check")).toContainText("Meter and receipt agree");
  await expect(button(page, "Trace " + session)).toBeVisible();
});

test("a late report from a sold charger shows its own equipment, not the replacement's", async ({ page }) => {
  await page.evaluate(ports => { (window as any).__kwtycoon_ocpp_ports = ports; }, [
    { ...port, commissioned_ts: stamp(0), decommissioned_ts: stamp(30), max_power_kw: 11 },
    { ...port, commissioned_ts: stamp(30), max_power_kw: 150 },
  ]);
  const wire = [2, "end", "StopTransaction", { transactionId: 73, meterStop: 6000, timestamp: stamp(4) }];
  await send(page, "ocpp", [frame("chg_01", 30, wire)]);
  await rows(page).filter({ hasText: "StopTransaction" }).click();
  await expect(page.locator(".pf-detail")).toContainText(/Rated power\s*11\b/);
  await expect(page.locator(".pf-detail")).toContainText("Retired");
});

test("a charger repaired before opening no longer counts as faulted", async ({ page }) => {
  // Closing dates the last status a few seconds ahead of the game clock,
  // which then stands still until the station opens.
  const status = (seconds: number, value: string) => {
    const timestamp = `2026-01-02T00:00:0${seconds}Z`;
    return { ...frame("chg_01", 0, [2, value, "StatusNotification", { status: value, timestamp }]), timestamp };
  };
  await page.evaluate(ports => { (window as any).__kwtycoon_ocpp_ports = ports; }, [port]);
  await send(page, "ocpp", [status(3, "Faulted")]);
  await expect(stats(page).last()).toHaveText("1");
  await send(page, "ocpp", [status(0, "Available")]);
  await expect(stats(page).last()).toHaveText("0");
});

// A second visit took the meter from 101.48263 to 194.15739 kWh. OCPP
// rounded those registers in opposite directions, leaving a 92,674 Wh delta.
for (const [energy, rounded] of [
  [92.67475891113281, "92.674759"], [92.67325, "92.67325"],
  [92.675, null], [92.673, null],
] as const) {
  test(`whole-Wh registers reconcile a ${energy} kWh receipt at meter precision`, async ({ page }) => {
    const start = frame("chg_01", 1, [2, "id-1", "StartTransaction", { idTag: "VID:car-1", meterStart: 101483 }]);
    const end = frame("chg_01", 4, [2, "end", "StopTransaction", { transactionId: 73, meterStop: 194157 }]);
    await send(page, "ocpp", [start, reply, end]);
    const receipt = ocpi("CDR POST", 4, { ...JSON.parse(visits[4].msg), total_energy: energy });
    await send(page, "ocpi", [visits[0], receipt]);
    await rows(page).filter({ hasText: "StopTransaction" }).click();
    if (rounded) {
      await expect(page.locator(".pf-check strong")).toHaveText("Meter and receipt agree within OCPP rounding");
      await expect(page.locator(".pf-check-line")).toContainText(["92.674 kWh", rounded + " kWh"]);
    } else {
      await expect(page.locator(".pf-mismatch")).toHaveText("Meter and receipt differ by 1 Wh");
    }
  });
}

test("a disputed receipt shows the meter difference and the site's grid load only during this visit", async ({ page }) => {
  await send(page, "ocpp", [call, reply, meter, stop]);
  await send(page, "openadr", [
    grid(0, 1, 250), grid(1, 1, 12), grid(2, 2, 181), grid(3, 1, 13), grid(5, 1, 270),
  ]);
  const receipt = ocpi("CDR POST", 4, { ...JSON.parse(visits[4].msg), total_energy: 4.15 });
  await send(page, "ocpi", [visits[0], receipt]);
  await rows(page).filter({ hasText: "StopTransaction" }).click();
  await expect(page.locator(".pf-mismatch")).toContainText("differ by 150 Wh");
  await page.getByRole("button", { name: /13 kW site peak during visit/ }).click();
  await expect(page.locator(".pf-trace")).toContainText(session);
  await expect(stats(page).first()).toHaveText("13");
  await expect(rows(page)).toHaveCount(2);
  const result = await download(page, "Matching messages · JSONL");
  expect(result.content.trim().split("\n").map(s => JSON.parse(s).timestamp)).toEqual([stamp(1), stamp(3)]);
  await button(page, "Clear trace").click();
  await expect(rows(page)).toHaveCount(5);
});

test("a receipt keeps the tariff published when that visit closed", async ({ page }) => {
  const tariff = (minute: number, price: number) => ocpi("Tariff PUT", minute, {
    id: "KWT-TOU-1", currency: "USD",
    elements: [
      { restrictions: { start_time: "09:00", end_time: "21:00" },
        price_components: [{ type: "ENERGY", price }] },
      { price_components: [{ type: "MAX_POWER", price: 25 }] },
    ],
  });
  const receipt = ocpi("CDR POST", 4, { ...JSON.parse(visits[4].msg),
    charging_periods: [{ tariff_id: "KWT-TOU-1" }] });
  await send(page, "ocpi", [tariff(0, 0.45), visits[0], receipt, tariff(5, 0.95)]);
  await button(page, "OCPI").click();
  await rows(page).filter({ hasText: "CDR POST" }).click();
  const detail = page.locator(".pf-detail");
  await expect(detail).toContainText("$0.45/kWh · 09:00–21:00");
  await expect(detail).toContainText("$25.00/kW");
  await expect(detail).toContainText("Published tariff");
  await expect(detail).not.toContainText("0.95");
});

test("the curtain tab clears the charger repair controls while the inspector is open", async ({ page }) => {
  const inspect = (open: boolean) => page.evaluate(visible => {
    (window as any).__kwtycoon_bridge = {
      app_state: "Playing",
      elements: visible ? { "Button_Close inspector": { width: 24 } } : {},
    };
  }, open);
  await button(page, "Close nerd curtain").click();
  const tab = button(page, "Open nerd curtain");
  const x = () => tab.evaluate(el => el.getBoundingClientRect().x);
  const middle = page.viewportSize()!.width / 2;
  await expect.poll(x).toBeGreaterThan(middle);
  await inspect(true);
  await expect.poll(x).toBe(0);
  await tab.click();
  await expect(page.locator("#protocol-feed")).toBeVisible();
  await inspect(false);
  await button(page, "Close nerd curtain").click();
  await expect.poll(x).toBeGreaterThan(middle);
});

test("photo mode hides the curtain and keeps collecting data", async ({ page }) => {
  const hud = (hidden: boolean) => page.evaluate(hud_hidden => {
    (window as any).__kwtycoon_bridge = { app_state: "Playing", hud_hidden };
  }, hidden);
  await hud(true);
  await expect(page.locator("#protocol-feed")).toBeHidden();
  await expect(page.locator("#nerd-curtain-tab")).toBeHidden();
  await send(page, "ocpp", [call, reply]);
  await hud(false);
  await button(page, "Open nerd curtain").click();
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page).first()).toContainText("StartTransaction");
});

test("battery and carbon histories plot their own readings and units", async ({ page }) => {
  await button(page, "OpenADR").click();
  function signal(minute: number, action: string, values: Record<string, number>) {
    return {
      timestamp: stamp(minute), action, ven_id: "bess-site-1", message_type: "Report",
      msg: JSON.stringify({ intervals: [{ payloads: Object.entries(values).map(([type, v]) => ({ type, values: [v] })) }] }),
    };
  }
  await send(page, "openadr", [
    signal(1, "BESS Telemetry", { SOC_PERCENT: 41, POWER_KW: -10 }),
    signal(2, "BESS Telemetry", { SOC_PERCENT: 43, POWER_KW: -7 }),
    signal(3, "GHG Signal", { GHG: 615 }), grid(4, 1, 55),
  ]);
  await rows(page).filter({ hasText: "BESS Telemetry" }).first().click();
  await button(page, "Signal history").click();
  await expect(stats(page)).toHaveText(["43", "-7", "2"]);
  await page.locator(".pf-stats button").filter({ hasText: "Battery power" }).click();
  await expect(page.locator(".pf-plot")).toHaveAttribute("aria-label", /Peak -7 kW/);
  await button(page, "Clear trace").click();
  await rows(page).filter({ hasText: "GHG Signal" }).click();
  await button(page, "Signal history").click();
  await expect(rows(page)).toHaveCount(1);
  await expect(page.locator(".pf-plot")).toHaveAttribute("aria-label", /Peak 615 g CO₂\/kWh/);
});

test("chart points open the original report, even for a peak on a previous page", async ({ page }) => {
  const reports = Array.from({ length: 101 }, (_, i) => ({
    ...grid(0, 1, i === 7 ? 46 : 12),
    timestamp: new Date(Date.parse(stamp(0)) + i * 1000).toISOString(),
  }));
  await send(page, "openadr", reports);
  await button(page, "OpenADR").click();
  await button(page, "Signals").click();
  const plot = page.locator(".pf-plot");
  await expect(plot).toHaveAttribute("aria-label", /Peak 46 kW/);
  await plot.press("Enter");
  await expect(page.locator(".pf-detail time")).toContainText("10:00:07");
  await expect(page.locator(".pf-detail")).toContainText("46 kW");
  await send(page, "openadr", [grid(2, 1, 50)]);
  await expect(button(page, "Resume live feed")).toContainText("Resume · 1");
  await page.keyboard.press("Escape");
  await expect(button(page, "Messages")).toHaveAttribute("aria-pressed", "true");
  // Chromium rounds clicks to CSS pixels. Use the nearest screen pixel
  // to the midpoint so the cursor and click address the same sample.
  const box = (await plot.boundingBox())!;
  const x = Math.round(box.x + box.width / 2);
  const y = Math.round(box.y + 8);
  await page.mouse.move(x, y);
  await expect(page.locator(".pf-cursor")).toContainText("10:00:50");
  await page.mouse.click(x, y);
  await expect(page.locator(".pf-detail time")).toContainText("10:00:50");
});

test("stepped rate changes stay separate from the station's retail price", async ({ page }) => {
  await button(page, "OpenADR").click();
  const price = (action: string, minute: number, rate: number) => ({
    ven_id: "grid-site-1", timestamp: stamp(minute), message_type: "Event", action,
    msg: JSON.stringify({ intervals: [{ payloads: [{ type: "PRICE", values: [rate] }] }] }),
  });
  await send(page, "openadr", [
    price("Price Signal", 1, 0.14), price("Price Signal", 2, 0.28),
    price("Customer Price Signal", 3, 0.5), grid(4, 1, 10),
  ]);
  await button(page, "Signals").click();
  await rows(page).filter({ has: page.getByText("Price Signal", { exact: true }) }).click();
  await button(page, "Signal history").click();
  await expect(rows(page)).toHaveCount(2);
  await expect(page.locator(".pf-stats [aria-pressed=true]")).toContainText("$0.280");
  await expect(page.locator(".pf-drawing path").first()).toHaveAttribute("d", /H[\d.]+V/);
  const plot = page.locator(".pf-plot");
  await plot.click({ position: { x: (await plot.boundingBox())!.width - 5, y: 8 } });
  await expect(page.locator(".pf-detail time")).toContainText("10:02:00");
  await expect(page.locator(".pf-detail h3")).toHaveText("Price Signal");
  await page.keyboard.press("Escape");
  await button(page, "Clear trace").click();
  await rows(page).filter({ hasText: "Customer Price Signal" }).click();
  await button(page, "Signal history").click();
  await expect(stats(page)).toHaveText(["$0.500", "1"]);
  await expect(page.locator(".pf-stats [aria-pressed=true]")).toContainText("Retail rate");
});

test("pause freezes both halves of an exchange, then handles invalid payloads and resets on a new game", async ({ page }) => {
  await send(page, "ocpp", [call]);
  await expect(rows(page)).toHaveCount(1);
  await button(page, "Pause live feed").click();
  await send(page, "ocpp", [reply, { id: "chg_03", timestamp: stamp(5), action: "Test", msg: "<b>bad JSON</b>" }]);
  await expect(button(page, "Resume live feed")).toContainText("Resume · 2");
  await rows(page).first().click();
  await expect(page.locator(".pf-wire")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await button(page, "Resume live feed").click();
  await expect(rows(page)).toHaveCount(2);
  await expect(rows(page).first()).toContainText("Unparsed payload");
  await rows(page).last().click();
  await expect(page.locator(".pf-wire")).toHaveCount(2);
  await page.evaluate(() => { (window as any).__kwtycoon_bridge = { app_state: "DayEnd" }; });
  await send(page, "ocpp", [meter]);
  await page.evaluate(() => { (window as any).__kwtycoon_bridge = { app_state: "Loading" }; });
  await expect(rows(page)).toHaveCount(0);
  await expect(button(page, "Pause live feed")).toBeVisible();
});

test("the monitor reads OCPP 2.0.1 transactions and distinguishes utility kW from kVA", async ({ page }) => {
  await page.evaluate(() => { (window as any).__kwtycoon_ocpp_ports = []; });
  const events = ["Started", "Updated", "Ended"].map((eventType, index) =>
    frame("DC-01", index, [2, "c" + index, "TransactionEvent", {
      ...(index === 0 ? { idToken: { idToken: "VID:000100000001", type: "Local" } } : {}),
      eventType, seqNo: index, transactionInfo: { transactionId: "site-1-attempt-2" },
      meterValue: [{ sampledValue: [
        { value: index * 500, unitOfMeasure: { unit: "Wh" }, measurand: "Energy.Active.Import.Register" },
        { value: index === 1 ? 20000 : 0, unitOfMeasure: { unit: "W" }, measurand: "Power.Active.Import" },
      ] }],
    }]));
  await send(page, "ocpp", [events[0], events[1],
    frame("DC-01", 1, [2, "occupied", "StatusNotification", { connectorStatus: "Occupied" }])]);
  await expect(stats(page)).toHaveText(["1 / 1", "20", "1", "0"]);
  await send(page, "ocpp", [events[2]]);
  await expect(rows(page)).toHaveCount(4);
  await expect(rows(page).nth(2)).toContainText("Updated · 20 kW · 0.5 kWh");
  await expect(rows(page).first()).toContainText("Ended · 0 kW · 1 kWh");
  await rows(page).last().click();
  await expect(page.locator(".pf-detail")).toContainText("VID:000100000001");
  await page.keyboard.press("Escape");
  const log = await download(page, "Matching messages · JSONL");
  expect(log.content).toContain("VID:000100000001");
  await button(page, "Resume live feed").click();
  await button(page, "OpenADR").click();
  const signals = ["KW", "KVA"].map((units, i) => ({
    timestamp: stamp(i), ven_id: "site-1", message_type: "Event", action: "Import limit",
    msg: JSON.stringify({ payloadDescriptors: [{ payloadType: "IMPORT_CAPACITY_LIMIT", units }],
      intervals: [{ payloads: [{ type: "IMPORT_CAPACITY_LIMIT", values: [50] }] }] }),
  }));
  await send(page, "openadr", signals);
  await expect(rows(page).first()).toContainText("50 kVA");
  await expect(rows(page).last()).toContainText("50 kW");
});

test("a delayed network start links its OCPP register, OCPI record and OpenADR demand by physical visit", async ({ page }) => {
  const id = "DC-01-2";
  const token = "000100000001";
  const events = ["Started", "Ended"].map((eventType, i) => ({
    ...frame("DC-01", i * 3, [2, "txn-" + i, "TransactionEvent", {
      eventType, seqNo: i, transactionInfo: { transactionId: "T2" },
      meterValue: [{ sampledValue: [{ value: 2 + i, unitOfMeasure: { unit: "Wh", multiplier: 3 } }] }],
    }]),
    site: 1, outlet_session: id, driver_token: "VID:" + token,
  }));
  await send(page, "ocpp", events);
  const details = { id, evse_uid: "DC-01", cdr_token: { uid: token } };
  await send(page, "ocpi", [
    { ...ocpi("Session started", 1, details, id), site: 1 },
    { ...ocpi("CDR", 3, { ...details, total_energy: 1, total_cost: { before_taxes: 0.5 } }, id), site: 1 },
  ]);
  await send(page, "openadr", [{
    timestamp: stamp(2), ven_id: "site-1", message_type: "Report", action: "Report",
    msg: JSON.stringify({ resources: [{ resourceName: "express", intervals: [
      { payloads: [{ type: "DEMAND", values: [50] }, { type: "USAGE", values: [0.4] }] },
    ] }] }),
  }]);
  await page.getByRole("searchbox").fill(token);
  await expect(rows(page)).toHaveCount(2);
  await rows(page).first().click();
  await expect(page.locator(".pf-check")).toContainText("Meter and receipt agree");
  await expect(page.locator(".pf-check .pf-check-line")).toContainText(["1 kWh", "1 kWh · $0.50", "50 kW highest reported average"]);
  await button(page, "Trace " + id).click();
  await expect(rows(page)).toHaveCount(2);
  await rows(page).first().click();
  await expect(page.locator(".pf-detail")).toContainText(token);
  await button(page, "OCPP · Txn T2").click();
  await expect(stats(page).first()).toHaveText("1");
});
