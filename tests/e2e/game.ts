import { expect, test as base, type Page } from "@playwright/test";

// A recoverable Bevy system failure can leave a working UI and a broken
// simulation. Check the whole context, including reloads and second tabs.
export const test = base.extend({
  page: async ({ page, context }, use) => {
    const failures = new Set<string>();
    context.on("weberror", event => failures.add(event.error().message));
    context.on("console", message => {
      const text = message.text();
      if (/Encountered an error in system|panicked at|Shader compilation failed/i.test(text)) {
        failures.add(text);
      }
    });
    await use(page);
    expect([...failures], "Unexpected errors during gameplay").toEqual([]);
  },
});

// The bridge is read-only. All actions use actual input events.
export interface ElementRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface BridgeState {
  app_state: string;
  perspective: boolean;
  light_clusters?: [number, number, number];
  hud_hidden: boolean;
  tutorial_step: string | null;
  day_number: number;
  cash: number;
  gross_revenue: number;
  operating_expenses: number;
  game_time: number;
  sessions_completed: number;
  energy_kwh: number;
  selected_build_tool: string | null;
  day_end_scroll_y: number | null;
  num_owned_sites: number;
  viewed_site_id: number | null;
  carousel_index: number;
  readings: Record<string, string>;
  elements: Record<string, ElementRect>;
}

export const IS_CI = !!process.env.CI;

export function log(msg: string): void {
  const ts = new Date().toISOString().slice(11, 23);
  console.log(`[e2e ${ts}] ${msg}`);
}

export async function bridge(page: Page): Promise<BridgeState | null> {
  return page.evaluate(() => (window as any).__kwtycoon_bridge ?? null);
}

function bridgeSummary(s: BridgeState | null): string {
  if (!s) return "bridge=null";
  const nEl = Object.keys(s.elements).length;
  return `state=${s.app_state} day=${s.day_number} gt=${s.game_time.toFixed(0)} cash=${s.cash.toFixed(0)} tool=${s.selected_build_tool ?? "-"} scroll_y=${s.day_end_scroll_y?.toFixed(1) ?? "-"} els=${nEl}`;
}

export async function logBridge(page: Page, label: string): Promise<BridgeState | null> {
  const s = await bridge(page);
  log(`${label}: ${bridgeSummary(s)}`);
  return s;
}

export async function waitForBridge(page: Page, timeout = 60_000): Promise<void> {
  await page.waitForFunction(
    () => (window as any).__kwtycoon_bridge != null,
    undefined,
    { timeout },
  );
}

export async function waitForState(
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
export async function waitForStateWithLogs(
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

export async function waitForElement(
  page: Page,
  name: string,
  timeout = 30_000,
): Promise<ElementRect> {
  const el = await page.waitForFunction(
    (n) => {
      // Bevy publishes the menu layout before the launch screen hands
      // input to the canvas. During its fade it is already inert.
      const launch = document.getElementById("game-launch");
      if (launch && !launch.hidden && !launch.inert) return null;
      const e = (window as any).__kwtycoon_bridge?.elements?.[n];
      return e && e.width > 1 && e.height > 1 ? e : null;
    },
    name,
    // The first WebGL frame can block animation callbacks during shader
    // compilation. Read the last published layout between frames too.
    { timeout, polling: 100 },
  );
  return el.jsonValue() as Promise<ElementRect>;
}

// Expected player prices stay independent of the runtime catalog.
const purchasePrices = { ChargerL2: 3_000, Transformer500kVA: 50_000, Transformer2500kVA: 175_000 };

/** Pick a visible pad away from the edge controls, then verify the purchase. */
export async function placeOnGrid(page: Page, tool: keyof typeof purchasePrices): Promise<void> {
  const kind = tool.startsWith("Transformer") ? "Transformer" : "Charger";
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
  const cost = purchasePrices[tool];
  await tapElementUntil(page, name, `Place ${kind}`, b => b.cash < cash);
  expect((await bridge(page))?.cash).toBe(cash - cost);
}

// Send one press. On slow renderers hold until Bevy acknowledges the
// action. Retrying a purchase could hide a dropped click or pay twice.
export async function tapElement(
  page: Page,
  name: string,
  accepted?: (state: BridgeState) => boolean,
  timeout = 30_000,
): Promise<void> {
  const el = await waitForElement(page, name, timeout);
  await page.mouse.move(el.x + el.width / 2, el.y + el.height / 2);
  if (name.startsWith("PlacementHint_")) {
    // Bevy needs the build palette's release and a world-space hover
    // before the purchase. On software WebGL a frame can exceed 300 ms.
    await page.evaluate(() => new Promise<void>(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    const pad = await waitForElement(page, name, timeout);
    if (pad.x !== el.x || pad.y !== el.y) {
      await page.mouse.move(pad.x + pad.width / 2, pad.y + pad.height / 2);
    }
  }
  await page.mouse.down();
  try {
    if (accepted) {
      await expect.poll(async () => {
        const state = await bridge(page);
        return !!state && accepted(state);
      }, {
        timeout,
        // Some work buttons disappear only briefly during a tool stroke.
        intervals: [50, 75, 100, 150],
        message: `Waiting for one press on ${name}`,
      }).toBe(true);
    } else {
      // For controls without an observable signal, allow a slow software
      // renderer a full frame to read the held pointer.
      await page.waitForTimeout(2_000);
    }
  } finally {
    await page.mouse.up();
  }
  await page.waitForTimeout(300);
}

export async function tapElementUntil(
  page: Page,
  name: string,
  label: string,
  accepted: (state: BridgeState) => boolean,
  timeout = 60_000,
): Promise<void> {
  await tapElement(page, name, accepted, timeout);
  await logBridge(page, label);
}

/** Open the First Street garage and return the pre-purchase state. */
export async function openServiceShift(page: Page): Promise<BridgeState> {
  await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
  await waitForElement(page, "NextButton", 120_000);
  await tapElementUntil(page, "NextButton", "Choose operator", b => !!b?.elements.StartButton?.width);
  await tapElementUntil(page, "StartButton", "Open welcome card", b =>
    !!b?.elements["Button_Open a company on service shift"]?.width);
  const initial = (await bridge(page))!;
  await tapElementUntil(page, "Button_Open a company on service shift", "Take over First Street", b =>
    !!b?.hud_hidden && !!b.elements["Button_Back to station"]?.width, 90_000);
  return initial;
}

/**
 * Skip the tutorial regardless of what step it's on.
 * Escape now skips both modal and pointer steps.
 */
export async function skipTutorial(page: Page): Promise<void> {
  const state = await bridge(page);
  if (!state?.tutorial_step) return;
  await page.keyboard.press("Escape");
  await page.waitForTimeout(500);
}

// Setup and the tutorial both run in Playing. A fixed delay after a key
// isn't enough on software WebGL, especially on the high-DPI tablet.
export async function enterClassicLot(page: Page): Promise<void> {
  await page.locator("#game-launch").waitFor({ state: "hidden", timeout: 90_000 });
  await tapElementUntil(page, "NextButton", "Choose operator", b => !!b.elements.StartButton?.width);
  await page.keyboard.press("Enter");
  await expect.poll(async () => !!(await bridge(page))?.tutorial_step, { timeout: 60_000 }).toBe(true);
  await skipTutorial(page);
  await expect.poll(async () => (await bridge(page))?.tutorial_step, { timeout: 60_000 }).toBeNull();
  await waitForState(page, "Playing");
}

export async function waitForFastDay(page: Page, retina: boolean): Promise<void> {
  // Fast days require at least 120 frames plus up to 60 for departures.
  // Retina SwiftShader can take five seconds per frame on a shared runner.
  if (retina) test.setTimeout(1_200_000);
  await waitForStateWithLogs(page, "DayEnd", retina ? 900_000 : 240_000);
}
