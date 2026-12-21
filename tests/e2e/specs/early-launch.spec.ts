import { readFileSync } from "node:fs";
import { join } from "node:path";
import { inflateSync } from "node:zlib";
import { expect, type Page } from "@playwright/test";
import { bridge, test, waitForElement } from "../game";

const saved = readFileSync(join(__dirname, "../../../src/save/tests/fixtures/first-street.kwt"), "utf8").trim();

// Local builds queue the real page events without loading Google's script.
async function gameStarts(page: Page) {
  return page.evaluate(() => (window as any).dataLayer.filter(
    (entry: IArguments) => entry[0] === "event" && entry[1] === "game_start",
  ).length);
}

test.beforeEach(async ({}, info) => {
  test.skip(info.project.name !== "iphone-14-landscape");
});

// A real network stall proves the controls do not depend on a partially
// initialized engine. All storage belongs to this disposable context.
async function holdEngine(page: Page, interact: () => Promise<void>, company?: string) {
  if (company) await page.addInitScript(value => localStorage.setItem("kwtycoon.company.b", value), company);
  let release!: () => void;
  const held = new Promise<void>(resolve => { release = resolve; });
  await page.route(/\.wasm(?:\.gz)?$/, async route => {
    await held;
    await route.continue();
  });
  try {
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await expect(page.locator("#launch-go")).toBeInViewport({ ratio: 1 });
    await interact();
    expect(await bridge(page)).toBeNull();
  } finally {
    release();
  }
  await page.waitForFunction(() => performance.getEntriesByName("kw-engine-ready").length > 0,
    null, { timeout: 120_000 });
  if (await page.locator("#launch-choice").isHidden()) {
    await expect(page.locator("#game-launch")).toBeHidden();
  }
}

test("early operator and name reach the first checkpoint", async ({ page }) => {
  await holdEngine(page, async () => {
    await page.getByRole("radio", { name: /Mallard/ }).check();
    const field = page.getByLabel("Operator name");
    await field.fill("  ");
    await expect(page.locator("#launch-go")).toBeDisabled();
    await field.fill("  Main: Éclair  ");
    await field.press("Enter");
    await expect(page.locator("#launch-confirm")).toContainText("Mallard");
    await expect(page.locator("#launch-go")).toBeHidden();
  });
  await waitForElement(page, "TutorialSkipButton");
  expect(await gameStarts(page)).toBe(1);
  const record = await page.evaluate(() => localStorage.getItem("kwtycoon.company.a") ??
    localStorage.getItem("kwtycoon.company.b"));
  expect(record).toMatch(/^KWT5:/);
  const company = JSON.parse(inflateSync(Buffer.from(record!.split(":")[3], "base64")).toString());
  expect(company.profile).toMatchObject({ name: "Main: Éclair", character: "Mallard" });
  expect(company.environment.weather).toEqual({
    current_weather: "Sunny", temperature_f: 75, forecast: ["Sunny", "Overcast"],
  });
  expect(await bridge(page)).toMatchObject({ weather: company.environment.weather });
});

test("early Continue restores the checked save without a second press", async ({ page }) => {
  await holdEngine(page, async () => {
    await page.getByRole("button", { name: "Continue company" }).click();
    await expect(page.locator("#launch-confirm")).toContainText("company");
  }, saved);
  await waitForElement(page, "StartDayButton");
  expect(await gameStarts(page)).toBe(0);
  expect(await bridge(page)).toMatchObject({ perspective: true, cash: 997000, tutorial_step: null });
});

test("earlier formats are never offered as Continue during download", async ({ page }) => {
  const older = saved.replace(/^KWT5:/, "KWT4:");
  await holdEngine(page, async () => {
    await expect(page.getByRole("button", { name: "Continue company" })).toHaveCount(0);
  }, older);
  expect(await page.evaluate(() => localStorage.getItem("kwtycoon.company.b"))).toBe(older);
});

test("early Continue leaves a damaged save for review", async ({ page }) => {
  const damaged = saved.slice(0, 41);
  await holdEngine(page, async () => {
    await page.getByRole("button", { name: "Continue company" }).click();
  }, damaged);
  await waitForElement(page, "NextButton");
  expect(await page.evaluate(() => localStorage.getItem("kwtycoon.company.b"))).toBe(damaged);
  expect(await page.evaluate(() => localStorage.getItem("kwtycoon.company.a"))).toBeNull();
});

test("early Start cannot overwrite a save that arrives during download", async ({ page }) => {
  await holdEngine(page, async () => {
    await page.locator("#launch-go").click();
    await page.evaluate(value => localStorage.setItem("kwtycoon.company.a", value), saved);
  });
  await waitForElement(page, "Button_Continue company");
  expect(await gameStarts(page)).toBe(0);
  await waitForElement(page, "Button_Explore sites");
  expect((await bridge(page))!.elements["Button_Weekly challenge"]).toBeUndefined();
  expect(await page.evaluate(() => localStorage.getItem("kwtycoon.company.a"))).toBe(saved);
});

test("engine readiness preserves an unfinished name and the full menu", async ({ page }) => {
  const field = page.getByLabel("Operator name");
  await holdEngine(page, async () => {
    await field.fill("River");
  });
  await expect(field).toHaveValue("River");
  await expect(field).toBeFocused();
  await page.keyboard.type(" City");
  await expect(field).toHaveValue("River City");
  await page.getByRole("button", { name: "Full menu" }).click();
  await expect(page.locator("#game-launch")).toBeHidden();
  await waitForElement(page, "NextButton");
  await waitForElement(page, "Button_Explore sites");
  expect((await bridge(page))!.elements["Button_Weekly challenge"]).toBeUndefined();
});

test("early Start accepts one press during engine startup", async ({ page }) => {
  let notify!: () => void;
  const starting = new Promise<void>(resolve => { notify = resolve; });
  await page.exposeFunction("engineStarting", notify);
  await page.addInitScript(() => {
    addEventListener("TrunkApplicationStarted", () => (window as any).engineStarting(), { once: true });
    addEventListener("pointerdown", e => {
      if ((e.target as Element).closest("#launch-go")) performance.mark("test-start-press");
    }, true);
  });
  // Position the pointer before the main thread gets busy. A locator
  // click waits for stable frames and can miss the entire startup window.
  const loaded = holdEngine(page, async () => {
    await page.getByLabel("Operator name").fill("During startup");
    await page.locator("#launch-go").hover();
  });
  await starting;
  await page.mouse.down();
  await page.mouse.up();
  await loaded;
  await waitForElement(page, "TutorialSkipButton");
  const [press, ready] = await page.evaluate(() => [
    performance.getEntriesByName("test-start-press").map(e => e.startTime),
    performance.getEntriesByName("kw-engine-ready")[0].startTime,
  ] as const);
  expect(press).toHaveLength(1);
  expect(press[0]).toBeLessThan(ready);
  expect((await bridge(page))!.cash).toBe(1_000_000);
});

test("early Continue recovers from a damaged station art pack", async ({ page }) => {
  const requests: string[] = [];
  await page.route(/\/station-[a-f0-9]+\.bin(?:\.gz)?$/, route => {
    requests.push(route.request().url());
    return route.fulfill({ body: "bad", contentType: "application/octet-stream" });
  });
  const image = page.waitForResponse(r => /\/assets\/chargers\/.*\.png$/.test(r.url()) && r.ok(),
    { timeout: 120_000 });
  await holdEngine(page, () => page.locator("#launch-go").click(), saved);
  await waitForElement(page, "StartDayButton");
  await image;
  if (await page.locator("#game-launch").getAttribute("data-station")) {
    expect(requests.filter(url => url.endsWith(".bin"))).toHaveLength(1);
  }
  expect((await bridge(page))!.cash).toBe(997_000);
});
