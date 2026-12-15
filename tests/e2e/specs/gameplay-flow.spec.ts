import { test, expect, Page } from "@playwright/test";

// ── Bridge helpers ──────────────────────────────────────────────────
// The bridge is READ-ONLY. All interactions use real device input.

interface ElementRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface BridgeState {
  app_state: string;
  perspective: boolean;
  hud_hidden: boolean;
  tutorial_step: string | null;
  day_number: number;
  cash: number;
  game_time: number;
  sessions_completed: number;
  energy_kwh: number;
  selected_build_tool: string | null;
  day_end_scroll_y: number | null;
  num_owned_sites: number;
  viewed_site_id: number | null;
  carousel_index: number;
  elements: Record<string, ElementRect>;
}

const IS_CI = !!process.env.CI;

function log(msg: string): void {
  const ts = new Date().toISOString().slice(11, 23);
  console.log(`[e2e ${ts}] ${msg}`);
}

async function bridge(page: Page): Promise<BridgeState | null> {
  return page.evaluate(() => (window as any).__kwtycoon_bridge ?? null);
}

function bridgeSummary(s: BridgeState | null): string {
  if (!s) return "bridge=null";
  const nEl = Object.keys(s.elements).length;
  return `state=${s.app_state} day=${s.day_number} gt=${s.game_time.toFixed(0)} cash=${s.cash.toFixed(0)} tool=${s.selected_build_tool ?? "-"} els=${nEl}`;
}

async function logBridge(page: Page, label: string): Promise<BridgeState | null> {
  const s = await bridge(page);
  log(`${label}: ${bridgeSummary(s)}`);
  return s;
}

async function waitForBridge(page: Page, timeout = 60_000): Promise<void> {
  await page.waitForFunction(
    () => (window as any).__kwtycoon_bridge != null,
    undefined,
    { timeout },
  );
}

async function waitForState(
  page: Page,
  state: string,
  timeout = 60_000,
): Promise<void> {
  await page.waitForFunction(
    (s) => (window as any).__kwtycoon_bridge?.app_state === s,
    state,
    { timeout },
  );
}

/**
 * Wait for a state, logging bridge status periodically so CI output
 * shows progress even when the wait is long.
 */
async function waitForStateWithLogs(
  page: Page,
  state: string,
  timeout: number,
  logIntervalMs = 10_000,
): Promise<void> {
  const deadline = Date.now() + timeout;
  while (Date.now() < deadline) {
    const s = await bridge(page);
    if (s?.app_state === state) {
      log(`Reached state=${state} (gt=${s.game_time.toFixed(0)})`);
      return;
    }
    log(
      `Waiting for ${state}: ${bridgeSummary(s)}`,
    );
    const remaining = deadline - Date.now();
    if (remaining <= 0) break;
    await page.waitForTimeout(Math.min(logIntervalMs, remaining));
  }
  const final = await bridge(page);
  if (final?.app_state === state) return;
  throw new Error(
    `Timed out waiting for state=${state} after ${timeout}ms. Last: ${bridgeSummary(final)}`,
  );
}

async function waitForElement(
  page: Page,
  name: string,
  timeout = 30_000,
): Promise<ElementRect> {
  const el = await page.waitForFunction(
    (n) => {
      const e = (window as any).__kwtycoon_bridge?.elements?.[n];
      return e && e.width > 1 && e.height > 1 ? e : null;
    },
    name,
    { timeout },
  );
  return el.jsonValue() as Promise<ElementRect>;
}

/** Pick a visible pad away from the edge controls, then verify the purchase. */
async function placeOnGrid(
  page: Page,
  kind: "Charger" | "Transformer",
  tool: string,
): Promise<void> {
  const target = await page.waitForFunction(
    ({ prefix, tool }) => {
      const state: BridgeState | undefined = (window as any).__kwtycoon_bridge;
      if (state?.selected_build_tool !== tool) return null;
      let nearest = "";
      let distance = Infinity;
      for (const [key, rect] of Object.entries(state.elements)) {
        if (!key.startsWith(prefix)) continue;
        const x = rect.x + rect.width / 2;
        const y = rect.y + rect.height / 2;
        if (x <= 0 || x >= innerWidth || y <= 0 || y >= innerHeight) continue;
        const d = Math.hypot(x - innerWidth / 2, y - innerHeight / 2);
        if (d < distance) {
          nearest = key;
          distance = d;
        }
      }
      return nearest ? { name: nearest, cash: state.cash } : null;
    },
    { prefix: `PlacementHint_${kind}_`, tool },
    { timeout: 15_000 },
  );
  const { name, cash } = (await target.jsonValue())!;
  await tapElementUntil(page, name, `Place ${kind}`, b => !!b && b.cash < cash);
}

/**
 * Tap the center of a named element using real pointer input.
 *
 * The hold time must exceed the longest possible Bevy frame duration
 * so that at least one frame sees the mouse held down and sets
 * `Interaction::Pressed`.  In CI (debug WASM + SwiftShader on large
 * viewports) frames can exceed 1 second, so we hold for 2s.
 */
async function tapElement(
  page: Page,
  name: string,
  holdMs = 2_000,
): Promise<void> {
  const el = await waitForElement(page, name);
  const cx = el.x + el.width / 2;
  const cy = el.y + el.height / 2;
  await page.mouse.move(cx, cy);
  await page.mouse.down();
  await page.waitForTimeout(holdMs);
  await page.mouse.up();
  await page.waitForTimeout(300);
}

/**
 * Tap a named element, keeping the mouse held down while polling the
 * bridge until `check` returns true.  This adapts to arbitrarily slow
 * frame rates — the mouse stays pressed until Bevy processes the frame
 * and the expected state change is observed.
 *
 * Re-fetches the element position on each attempt so layout shifts
 * between retries don't cause stale coordinates.
 */
async function tapElementUntil(
  page: Page,
  name: string,
  label: string,
  check: (b: BridgeState | null) => boolean,
  timeout = 60_000,
): Promise<void> {
  const deadline = Date.now() + timeout;
  let attempt = 0;

  while (Date.now() < deadline) {
    attempt++;
    const el = await waitForElement(page, name, Math.min(10_000, deadline - Date.now()));
    const cx = el.x + el.width / 2;
    const cy = el.y + el.height / 2;
    await page.mouse.move(cx, cy);
    await page.mouse.down();

    // Poll while holding — mouse stays pressed so any Bevy frame will
    // see Interaction::Pressed regardless of frame rate.
    const holdEnd = Math.min(Date.now() + 20_000, deadline);
    while (Date.now() < holdEnd) {
      await page.waitForTimeout(500);
      const s = await bridge(page);
      if (check(s)) {
        await page.mouse.up();
        log(`${label} succeeded on attempt ${attempt}: ${bridgeSummary(s)}`);
        return;
      }
    }
    await page.mouse.up();
    await page.waitForTimeout(300);
    log(`${label} attempt ${attempt} still pending, retrying...`);
  }

  const final_ = await bridge(page);
  throw new Error(
    `${label}: failed after ${attempt} attempts (${timeout}ms). Last: ${bridgeSummary(final_)}`,
  );
}

/**
 * Take a named debug screenshot. Skipped in CI to save time
 * (SwiftShader screenshots are slow and the artifacts are rarely useful).
 */
async function snap(page: Page, name: string): Promise<void> {
  if (IS_CI) return;
  try {
    const w = page.viewportSize()?.width ?? 0;
    await page.screenshot({
      path: `test-results/gameplay-flow/${w}/${name}.png`,
      timeout: 30_000,
    });
  } catch {
    // Debug screenshots are non-essential; swallow timeout/render errors.
  }
}

/**
 * Skip the tutorial regardless of what step it's on.
 * Escape now skips both modal and pointer steps.
 */
async function skipTutorial(page: Page): Promise<void> {
  const state = await bridge(page);
  if (!state?.tutorial_step) return;
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
}

// ── Test ─────────────────────────────────────────────────────────────

// A reload destroys the WASM heap, all Bevy entities and the previous bridge.
// Inspect the real save and use the same button as a returning player.
async function reloadCompany(page: Page, expected: BridgeState, day: number): Promise<void> {
  await expect.poll(() => page.evaluate(() =>
    ["a", "b"].some(slot => localStorage.getItem("kwtycoon.company." + slot)?.startsWith("KWT1:")),
  )).toBe(true);
  await page.reload({ waitUntil: "domcontentloaded" });
  await waitForElement(page, "Button_Continue company", 120_000);
  await snap(page, "return-home");
  await tapElementUntil(page, "Button_Continue company", "Reopen saved company", b =>
    !!b && b.app_state === "Playing" && !b.elements["Button_Continue company"] &&
    b.num_owned_sites === expected.num_owned_sites && b.day_number === day &&
    b.cash === expected.cash && !b.tutorial_step);
  const resumed = (await bridge(page))!;
  expect(resumed.game_time).toBe(0);
  expect(resumed.viewed_site_id).toBe(expected.viewed_site_id);
  expect(resumed.perspective).toBe(expected.perspective);
  expect(resumed.sessions_completed).toBe(expected.sessions_completed);
  expect(resumed.energy_kwh).toBe(expected.energy_kwh);
  await snap(page, "return-station");
}

function companyCopies(page: Page) {
  return page.evaluate(() =>
    ["a", "b"].map(slot => localStorage.getItem("kwtycoon.company." + slot)),
  );
}

async function startClassicCompany(page: Page) {
  await waitForElement(page, "NextButton", 90_000);
  await tapElementUntil(page, "NextButton", "Choose operator", b => !!b?.elements.StartButton?.width);
  await tapElementUntil(page, "StartButton", "Begin tutorial", b => !!b?.tutorial_step);
  await skipTutorial(page);
  await expect.poll(async () => (await bridge(page))?.tutorial_step).toBeNull();
}

function chooseAction(page: Page, button: string, next: string) {
  return tapElementUntil(page, "Button_" + button, button, b => !!b?.elements["Button_" + next]?.width);
}

test.describe("Full gameplay flow", () => {
  test.setTimeout(480_000);

  test("a damaged copy falls back and two damaged copies need confirmation", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    await page.goto("/?view=2d#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await expect.poll(async () => (await companyCopies(page)).filter(Boolean).length).toBe(2);
    const initial = (await bridge(page))!;
    const before = await companyCopies(page);
    await page.keyboard.press("Digit1");
    await placeOnGrid(page, "Charger", "ChargerL2");
    await expect.poll(() => companyCopies(page)).not.toEqual(before);
    const damaged = await page.evaluate(() => {
      const keys = ["kwtycoon.company.a", "kwtycoon.company.b"];
      const sequence = (key: string) => Number(localStorage.getItem(key)?.split(":")[1]);
      const head = sequence(keys[0]) > sequence(keys[1]) ? keys[0] : keys[1];
      localStorage.setItem(head, "KWT1:truncated");
      return keys.map(key => localStorage.getItem(key));
    });
    await reloadCompany(page, initial, 1);
    expect(await companyCopies(page)).toEqual(damaged);

    await page.evaluate(() => {
      for (const slot of ["a", "b"]) localStorage.setItem("kwtycoon.company." + slot, "KWT1:truncated");
    });
    await page.reload({ waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Replace save...");
    await chooseAction(page, "Replace save...", "Replace");
    await chooseAction(page, "Cancel", "Replace save...");
    expect(await companyCopies(page)).toEqual(["KWT1:truncated", "KWT1:truncated"]);
    await chooseAction(page, "Replace save...", "Replace");
    await chooseAction(page, "Replace", "Save now");
    const fresh = (await bridge(page))!;
    await reloadCompany(page, fresh, 1);
    expect((await companyCopies(page)).every(s => s?.startsWith("KWT1:1:"))).toBe(true);
  });

  test("a full browser keeps both saves until retry and a practice run leaves them alone", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    const copies = () => companyCopies(page);
    const press = (button: string, next: string) => chooseAction(page, button, next);
    await page.goto("/?view=2d#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await expect.poll(async () => (await copies()).filter(Boolean).length).toBe(2);
    const before = await copies();

    // Only simulate the storage failure. Purchases, retries, leaving the
    // attempt and reopening a station all go through normal game controls.
    await page.evaluate(() => {
      const write = Storage.prototype.setItem;
      Storage.prototype.setItem = function (key, value) {
        if (key.startsWith("kwtycoon.company.")) throw new DOMException("Full", "QuotaExceededError");
        write.call(this, key, value);
      };
      (window as any).restoreStorage = () => { Storage.prototype.setItem = write; };
    });
    await page.keyboard.press("Digit1");
    await placeOnGrid(page, "Charger", "ChargerL2");
    const built = (await bridge(page))!;
    await page.keyboard.press("Escape");
    await page.waitForTimeout(800);
    if ((await bridge(page))?.app_state !== "Paused") await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Retry save");
    expect(await copies()).toEqual(before);
    await page.evaluate(() => (window as any).restoreStorage());
    await press("Retry save", "Save now");
    const saved = await copies();
    expect(saved).not.toEqual(before);

    await page.goto("/?view=2d", { waitUntil: "domcontentloaded" });
    await page.getByRole("button", { name: /RETURN TO GAME.*2D/ }).click();
    await waitForElement(page, "Button_Continue company", 90_000);
    await press("New game", "Keep company");
    await press("Keep company", "Weekly challenge");
    await press("Weekly challenge", "Start challenge");
    await press("Previous week", "Start practice");
    await tapElementUntil(page, "Button_Start practice", "Practice an earlier week",
      b => !!b && b.app_state === "Playing" && !b.elements["Button_Start practice"] &&
        !!b.elements["Button_Hide"] && b.cash !== built.cash);
    await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Leave challenge");
    await press("Leave challenge", "End attempt");
    await press("End attempt", "Continue company");
    expect(await copies()).toEqual(saved);
    await reloadCompany(page, built, 1);
  });

  test("3D service shift buys one site and reopens its repair on a cold start", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    test.setTimeout(480_000);
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await waitForElement(page, "NextButton", 120_000);
    await tapElementUntil(page, "NextButton", "Choose operator", b => !!b?.elements.StartButton?.width);
    await tapElementUntil(page, "StartButton", "Open welcome card", b =>
      !!b?.elements["Button_Open a company on service shift"]?.width);
    const initial = (await bridge(page))!;
    await tapElementUntil(page, "Button_Open a company on service shift", "Take over First Street", b =>
      !!b?.hud_hidden && !!b.elements["Button_Back to station"]?.width, 90_000);
    const opened = (await bridge(page))!;
    expect(opened.perspective).toBe(true);
    expect(opened.cash).toBe(initial.cash - 240_000);
    expect(opened.num_owned_sites).toBe(1);
    await expect(page.locator("#nerd-curtain-tab")).toBeHidden();
    await waitForElement(page, "Button_Cable A · Cut");
    await page.keyboard.press("Enter");
    await waitForElement(page, "Button_Stop bookings", 90_000);
    await page.keyboard.press("p");
    await waitForElement(page, "Button_Resume job");
    const paused = (await bridge(page))!.game_time;
    await tapElementUntil(page, "Button_Resume job", "Resume service", b =>
      !!b?.elements["Button_Stop bookings"]?.width && b.game_time > paused);

    // A live day restarts at its morning checkpoint. J should find the
    // damaged charger without buying the site again or running the tutorial.
    await reloadCompany(page, opened, 1);
    await page.keyboard.press("j");
    await waitForElement(page, "Button_Cable A · Cut");
    expect((await bridge(page))?.cash).toBe(opened.cash);
    expect((await bridge(page))?.hud_hidden).toBe(true);
  });

  test("3D game builds a station, changes views and opens for charging", async ({ page }, info) => {
    // Exercise the actual WebGL scene once per run on the smallest landscape
    // viewport. The other projects still exercise launch and the classic HUD.
    test.skip(!["iphone-14-landscape", "desktop-chromium"].includes(info.project.name));
    const failures: string[] = [];
    const models = new Set<string>();
    const wasm: string[] = [];
    page.on("request", request => {
      const path = new URL(request.url()).pathname;
      if (path.endsWith(".wasm")) wasm.push(request.url());
      // Headless Chromium mutes speakers by itself. Check that opening the
      // station in an automated game never starts a music request either.
      if (path.includes("/sounds/background-sound")) failures.push(path);
    });
    page.on("pageerror", error => failures.push(error.message));
    page.on("console", msg => {
      if (/panicked at|%cERROR%c|Shader compilation failed/i.test(msg.text())) {
        failures.push(msg.text());
      }
    });
    page.on("response", response => {
      const path = new URL(response.url()).pathname;
      if (path.endsWith(".glb")) models.add(path);
      if (path.includes("/v2/") && !response.ok()) failures.push(path);
    });
    await page.goto("/", { waitUntil: "domcontentloaded" });
    expect(models.size).toBe(0);
    expect(wasm).toHaveLength(0);
    await expect(page.locator("#nerd-curtain-tab")).toBeHidden();
    await page.getByRole("button", { name: /PLAY NOW.*3D/ }).click({ timeout: 60_000 });
    await waitForElement(page, "NextButton", 120_000);
    expect(wasm).toHaveLength(1);
    expect(models.size).toBeGreaterThan(0);
    await tapElementUntil(page, "NextButton", "Choose operator", b => !!b?.elements.StartButton?.width);
    await tapElementUntil(page, "StartButton", "Open tutorial", b => !!b?.tutorial_step);
    await tapElementUntil(page, "TutorialSkipButton", "Enter lot", b => !!b?.perspective && !b.tutorial_step);
    const initial = (await bridge(page))!;
    await page.keyboard.press("Digit1");
    await expect.poll(async () => (await bridge(page))?.selected_build_tool, { timeout: 30_000 }).toBe("ChargerL2");
    await tapElementUntil(page, "PlacementHint_Charger_0", "Place Level 2", b => !!b && b.cash < initial.cash);
    await page.keyboard.press("Escape");
    const built = (await bridge(page))!;
    await tapElementUntil(page, "Button_Camera", "Open camera controls", b => !!b?.elements["Button_Switch to 2D"]?.width);
    await tapElementUntil(page, "Button_Switch to 2D", "Overhead view", b => b?.perspective === false);
    await tapElementUntil(page, "Button_Back to 3D", "Restore perspective", b => b?.perspective === true);
    expect((await bridge(page))?.cash).toBe(built.cash);
    await tapElementUntil(page, "StartDayButton", "Open station", b => !!b && b.game_time > 0);
    await page.waitForFunction(() => (window as any).__kwtycoon_ocpp_ports?.length > 0);
    await page.keyboard.press("F2");
    const curtain = page.locator("#protocol-feed");
    await expect(curtain).toBeVisible({ timeout: 30_000 });
    // Use the keyboard path here. A single SwiftShader frame of the live
    // station can exceed Playwright's pointer layout-stability timeout.
    await curtain.getByRole("button", { name: "Chargers", exact: true }).press("Enter");
    await expect(curtain.locator(".pf-row").first()).toContainText("chg_", { timeout: 30_000 });
    for (const [protocol, action] of [["OpenADR", "Price Signal"], ["OCPI", "Location PUT"]]) {
      await curtain.getByRole("button", { name: protocol, exact: true }).press("Enter");
      await curtain.getByRole("searchbox").fill(action);
      await expect(curtain.locator(".pf-row").first()).toContainText(action, { timeout: 30_000 });
    }
    await page.keyboard.press("F2");
    await expect(curtain).toBeHidden();
    await expect(page.locator("canvas")).toBeFocused();
    expect((await bridge(page))?.perspective).toBe(true);
    if (info.project.name === "iphone-14-landscape") {
      // Back hides the running game within the same document. A fresh
      // reload is a different path and must restore the saved morning.
      await page.goBack();
      await expect(page.locator("#splash-page")).toBeVisible();
      await waitForState(page, "Paused");
      const paused = (await bridge(page))!;
      expect(paused.game_time).toBeGreaterThan(0);
      await page.getByRole("button", { name: /RETURN TO GAME.*3D/ }).click({ timeout: 60_000 });
      await waitForElement(page, "Button_Resume", 60_000);
      expect((await bridge(page))!.game_time).toBe(paused.game_time);
      expect(wasm).toHaveLength(1);
      await tapElementUntil(page, "Button_Resume", "Resume live shift",
        b => !!b && b.app_state === "Playing" && b.game_time > paused.game_time);
      await reloadCompany(page, built, built.day_number);
      await tapElementUntil(page, "StartDayButton", "Start recovered shift", b => !!b && b.game_time > 0);
    }
    expect(failures).toEqual([]);
  });

  test("add charger and transformer, run a fast day, inspect the report and rent a site", async ({
    page,
  }, testInfo) => {
    const vp = page.viewportSize()!;
    log(`Viewport: ${vp.width}×${vp.height}  project=${testInfo.project.name}  CI=${IS_CI}`);

    // Skip portrait viewports — the rotate-device prompt blocks interaction.
    if (vp.height > vp.width && vp.width <= 1024) {
      test.skip();
      return;
    }

    // ── 1. Splash page → Play Now ──────────────────────────────────
    // Exercise the classic sidebar, KPI and location carousel controls.
    const perspectiveAssets: string[] = [];
    page.on("request", request => {
      if (new URL(request.url()).pathname.includes("/v2/")) perspectiveAssets.push(request.url());
    });
    await page.goto("/?view=2d", { waitUntil: "domcontentloaded" });
    const playBtn = page.locator("button", { hasText: "PLAY NOW" });
    await expect(playBtn).toBeVisible({ timeout: 60_000 });
    await playBtn.click({ timeout: 60_000 });
    log("Clicked PLAY NOW");

    // Wait for canvas + bridge to initialise.
    await expect(page.locator("canvas")).toBeAttached({ timeout: 60_000 });
    await page.locator("canvas").click({ position: { x: 10, y: 10 }, force: true });
    await page.waitForTimeout(500);
    await waitForBridge(page, 60_000);
    await logBridge(page, "Bridge ready");
    await snap(page, "01-bridge-ready");

    // ── 2. Character setup ─────────────────────────────────────────
    await waitForElement(page, "NextButton", 60_000);

    // Tap "Next" to accept the default character.
    await tapElement(page, "NextButton");

    // Accept default name via Enter key.
    await page.waitForTimeout(500);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(1_000);

    // ── 3. Skip tutorial ───────────────────────────────────────────
    await waitForState(page, "Playing", 30_000);
    expect((await bridge(page))?.perspective).toBe(false);
    expect(perspectiveAssets).toEqual([]);
    await page.waitForTimeout(500);
    await skipTutorial(page);
    await logBridge(page, "Tutorial skipped");

    // ── 4. Place a charger ─────────────────────────────────────────
    await tapElementUntil(
      page,
      "BuildTool_ChargerL2",
      "Select charger tool",
      (b) => b?.selected_build_tool === "ChargerL2",
    );

    await placeOnGrid(page, "Charger", "ChargerL2");

    // ── 5. Place a transformer ─────────────────────────────────────
    await page.keyboard.press("Digit5");
    await placeOnGrid(page, "Transformer", "Transformer500kVA");

    // ── 6. Start day (retry until bridge confirms clock is running) ─
    await tapElementUntil(
      page,
      "StartDayButton",
      "Start day",
      (b) => b != null && b.game_time > 0,
    );

    // ── 7. Set fast speed ─────────────────────────────────────────
    await tapElement(page, "SpeedButton_Fast");
    await logBridge(page, "After speed button");

    // ── 8. Wait for end of day (with periodic logging) ──────────────
    // The 2x tablet rasterizes four times as many pixels on SwiftShader.
    const retina = testInfo.project.use.deviceScaleFactor === 2;
    await waitForStateWithLogs(page, "DayEnd", retina ? 340_000 : 240_000, 10_000);

    // Verify the bridge reports day 1.
    const dayEndState = await bridge(page);
    expect(dayEndState).not.toBeNull();
    expect(dayEndState!.app_state).toBe("DayEnd");
    expect(dayEndState!.day_number).toBe(1);
    log(`Day end verified: day=${dayEndState!.day_number} cash=${dayEndState!.cash.toFixed(0)}`);
    await snap(page, "08-day-end-summary");

    // ── 9. See summary — verify key day-end elements are present ────
    await waitForElement(page, "DayEndContinueButton", 10_000);
    await waitForElement(page, "KpiToggleButton", 10_000);
    log("Day-end summary elements visible");

    // A run may have no paid sessions if the only station fails early.
    // When it has sales, exercise the real end-of-day protocol producers.
    if (dayEndState!.sessions_completed > 0 && !retina) {
      expect(dayEndState!.energy_kwh).toBeGreaterThan(0);
      await page.keyboard.press("F2");
      const curtain = page.locator("#protocol-feed");
      await curtain.getByRole("button", { name: "OCPI", exact: true }).press("Enter");
      await curtain.getByRole("searchbox").fill("CDR POST");
      const receipt = curtain.locator(".pf-events .pf-row").first();
      await expect(receipt).toContainText("CDR POST", { timeout: 30_000 });
      await receipt.press("Enter");
      await expect(curtain.locator(".pf-check")).toContainText("Meter and receipt agree");
      await page.keyboard.press("F2");
      await expect(page.locator("canvas")).toBeFocused();
      log("Checked the receipt against the OCPP register");
    }

    // ── 10. Expand KPI view ─────────────────────────────────────────
    await tapElement(page, "KpiToggleButton");
    await page.waitForTimeout(1_000);
    log("Tapped KPI toggle to expand");
    await snap(page, "10-kpi-expanded");

    // ── 11. Scroll the day-end modal via pointer drag ─────────────
    const scrollEl = await waitForElement(page, "DayEndScrollBody", 10_000);
    const scrollCx = scrollEl.x + scrollEl.width / 2;
    const dragStartY = scrollEl.y + scrollEl.height * 0.7;
    const dragEndY = scrollEl.y + scrollEl.height * 0.2;

    const scrollBefore = (await bridge(page))?.day_end_scroll_y ?? 0;

    // Pointer drag: finger up = content scrolls down.
    // Longer step delays so slow CI frames actually see movement.
    const stepDelay = IS_CI ? 300 : 80;
    await page.mouse.move(scrollCx, dragStartY);
    await page.mouse.down();
    await page.waitForTimeout(stepDelay);
    const dragSteps = 10;
    for (let i = 1; i <= dragSteps; i++) {
      const t = i / dragSteps;
      await page.mouse.move(scrollCx, dragStartY + (dragEndY - dragStartY) * t);
      await page.waitForTimeout(stepDelay);
    }
    await page.mouse.up();
    await page.waitForTimeout(1_000);

    const scrollAfter = (await bridge(page))?.day_end_scroll_y ?? 0;
    log(`Scroll: ${scrollBefore.toFixed(1)} → ${scrollAfter.toFixed(1)}`);
    expect(scrollAfter).toBeGreaterThanOrEqual(scrollBefore);
    await snap(page, "11-scrolled");

    // ── 12. Verify clock / day info ─────────────────────────────────
    const clockState = await bridge(page);
    expect(clockState!.day_number).toBe(1);
    expect(clockState!.game_time).toBeGreaterThan(80_000);
    log(`Clock check: day=${clockState!.day_number} game_time=${clockState!.game_time.toFixed(0)}`);

    // ── 13. Closing on the report and pressing Continue must agree ──
    if (testInfo.project.name === "iphone-14-landscape") {
      await reloadCompany(page, clockState!, 2);
    } else {
      await tapElement(page, "DayEndContinueButton");
    }
    await waitForState(page, "Playing", 30_000);
    const day2State = await bridge(page);
    expect(day2State!.app_state).toBe("Playing");
    expect(day2State!.day_number).toBe(2);
    expect(day2State!.cash).toBe(dayEndState!.cash);
    expect(day2State!.num_owned_sites).toBe(1);
    log(`Continued to day 2: cash=${day2State!.cash.toFixed(0)} sites=${day2State!.num_owned_sites}`);
    await snap(page, "13-day2-playing");

    if (testInfo.project.name === "iphone-14-landscape") {
      // Both a booking and a repair offer can have two footer actions.
      // Keep the fold control reachable without accepting or declining.
      const hide = await waitForElement(page, "Button_Hide");
      expect(hide.y + hide.height).toBeLessThanOrEqual(vp.height);
      const beforeReview = await companyCopies(page);
      await chooseAction(page, "Hide", "Review");
      await chooseAction(page, "Review", "Hide");
      expect(await companyCopies(page)).toEqual(beforeReview);
    }

    // ── 14. Go to Locations panel ───────────────────────────────────
    // Rent panel children (CarouselButton, RentSiteButton) spawned via
    // deferred commands report zero ComputedNode size (Bevy layout quirk).
    // We use the RentPanel container rect as an anchor and click at
    // proportional offsets within it.
    await tapElement(page, "NavButton_Rent");
    await page.waitForTimeout(2_000);
    let panel = await waitForElement(page, "RentPanel", 15_000);
    log(`Locations panel visible: x=${panel.x.toFixed(0)} y=${panel.y.toFixed(0)} w=${panel.width.toFixed(0)} h=${panel.height.toFixed(0)}`);
    await snap(page, "14-locations-panel");

    // ── 15. Click Next carousel arrow ──────────────────────────────
    // The ">" button sits at ~17% from the panel top, near the right edge.
    const carouselNextX = panel.x + panel.width * 0.9;
    const carouselNextY = panel.y + panel.height * 0.17;

    await page.mouse.move(carouselNextX, carouselNextY);
    await page.mouse.down();
    await page.waitForTimeout(2_000);
    await page.mouse.up();
    await page.waitForTimeout(1_000);

    const carouselState = await bridge(page);
    expect(carouselState!.carousel_index).toBeGreaterThan(0);
    log(`Carousel advanced to index ${carouselState!.carousel_index}`);
    await snap(page, "15-location-2");

    // ── 16. Buy location 2 (Rent button in the card) ────────────────
    // After carousel advance, the panel content is rebuilt (different site
    // card). Re-fetch the panel rect so proportional offsets are accurate.
    await page.waitForTimeout(1_000);
    panel = await waitForElement(page, "RentPanel", 15_000);
    log(`Panel rect after carousel: x=${panel.x.toFixed(0)} y=${panel.y.toFixed(0)} w=${panel.width.toFixed(0)} h=${panel.height.toFixed(0)}`);

    const firstSiteId = day2State!.viewed_site_id;
    const rentBtnX = panel.x + panel.width * 0.5;
    const rentPcts = [0.92, 0.88, 0.95, 0.85, 0.80];

    for (const pct of rentPcts) {
      const rentBtnY = panel.y + panel.height * pct;
      log(`Buy location: trying pct=${pct} y=${rentBtnY.toFixed(0)}`);
      await page.mouse.move(rentBtnX, rentBtnY);
      await page.mouse.down();
      await page.waitForTimeout(2_000);
      await page.mouse.up();
      await page.waitForTimeout(500);
      const s = await bridge(page);
      if (s && s.num_owned_sites === 2) {
        log(`Buy succeeded at pct=${pct}`);
        break;
      }
    }

    const afterBuy = await bridge(page);
    expect(afterBuy!.num_owned_sites).toBe(2);
    log(`Bought location 2: sites=${afterBuy!.num_owned_sites} cash=${afterBuy!.cash.toFixed(0)} viewed=${afterBuy!.viewed_site_id}`);
    await snap(page, "16-bought-location-2");

    // ── 17. Verify purchase and new site view ───────────────────────
    expect(afterBuy!.viewed_site_id).not.toBe(firstSiteId);
    log(`Verified: 2 sites owned, viewing new site (id=${afterBuy!.viewed_site_id})`);
    await snap(page, "17-verified");

    if (testInfo.project.name === "iphone-14-landscape") {
      await reloadCompany(page, afterBuy!, 2);
    }

    log("Test complete");
  });

  test("two tabs cannot replace a newer company using an old confirmation or save", async ({ page, context }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    const url = "/?view=2d&mute=1#play";
    await page.goto(url, { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await expect.poll(async () => (await companyCopies(page)).filter(Boolean).length).toBe(2);
    const opening = await companyCopies(page);

    const other = await context.newPage();
    await other.goto(url, { waitUntil: "domcontentloaded" });
    await waitForElement(other, "Button_Continue company", 90_000);
    await chooseAction(other, "New game", "Start new game");

    // Buy something while the other window is still confirming replacement.
    await page.bringToFront();
    await page.keyboard.press("Digit1");
    await placeOnGrid(page, "Charger", "ChargerL2");
    await expect.poll(() => companyCopies(page)).not.toEqual(opening);
    const first = await companyCopies(page);
    const balance = (await bridge(page))!.cash;
    await page.keyboard.press("Escape");
    await page.waitForTimeout(800);
    if ((await bridge(page))?.app_state !== "Paused") await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Save now");

    await other.bringToFront();
    // The refreshed home controls can be laid out one frame before the
    // loading state ends. Wait for the input handlers to be live as well.
    await tapElementUntil(other, "Button_Start new game", "Reject old confirmation", b =>
      b?.app_state === "Playing" && !!b.elements["Button_Continue company"]?.width);
    await tapElementUntil(other, "Button_Continue company", "Review newer company", b =>
      !!b && b.app_state === "Playing" && !b.elements["Button_Continue company"] &&
      b.num_owned_sites === 1 && b.cash === balance);
    expect(await companyCopies(other)).toEqual(first);
    await other.keyboard.press("Digit1");
    await placeOnGrid(other, "Charger", "ChargerL2");
    await expect.poll(() => companyCopies(other)).not.toEqual(first);
    const latest = await companyCopies(other);
    const built = (await bridge(other))!;

    // Both a manual save and an explicit retry in the older session must
    // leave the later purchase intact. Reloading should adopt that purchase.
    await page.bringToFront();
    await chooseAction(page, "Save now", "Retry save");
    await tapElement(page, "Button_Retry save");
    expect(await companyCopies(page)).toEqual(latest);
    await reloadCompany(page, built, 1);
    expect(await companyCopies(page)).toEqual(latest);
  });
});
