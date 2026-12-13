import { expect, test } from "@playwright/test";

test.beforeEach(async ({ page }, info) => {
  test.skip(info.project.name !== "iphone-14-landscape");
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test("only Play starts the photo tour, with a way back after a failed download", async ({ page }) => {
  const photos: string[] = [];
  page.on("request", request => {
    if (request.url().includes("/ui/loading/")) photos.push(request.url());
  });
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  await page.route(/\.wasm(?:\.gz)?$/, async route => {
    await hold;
    await route.abort();
  });
  await page.goto("/?view=2d&mute=1", { waitUntil: "domcontentloaded" });
  expect(photos).toEqual([]);
  const launch = page.locator("#game-launch");
  try {
    await page.locator("button", { hasText: "PLAY NOW" }).click();
    await expect(launch).toBeVisible();
    await expect(launch.getByRole("link", { name: "Play in 3D" })).toHaveAttribute("href", /view=3d&mute=1#play$/);
    await expect(launch.locator(".launch-photos img")).toHaveAttribute("data-scene", "first-street");
    expect(photos).toHaveLength(1);
    await launch.getByRole("button", { name: "Previous tip" }).click();
    await expect(launch.locator("#launch-tip")).toContainText("Nerds");
    await expect(launch.locator(".launch-photos img")).toHaveAttribute("data-scene", "night");
    await launch.getByRole("button", { name: "Next tip" }).click();
    await expect(launch.locator("#launch-tip")).toContainText("Level 2");
    await expect(launch.locator(".launch-photos img")).toHaveCSS("animation-name", "none");
    await expect(launch.locator("#launch-next")).toBeInViewport({ ratio: 1 });
    await launch.getByRole("button", { name: "Next tip" }).click();
    await expect(launch.locator(".launch-photos img")).toHaveAttribute("data-scene", "dirtworks");
    await expect(launch.locator("#launch-tip")).toContainText("Dirtworks Depot");
    await expect(launch.locator("#launch-audio")).toBeHidden();
  } finally {
    release();
  }
  await expect(launch.getByRole("button", { name: "Try again" })).toBeVisible();
  await expect(launch.getByRole("progressbar")).toBeHidden();
  await page.goBack();
  await expect(page.locator("#splash-page")).toBeVisible();
  await expect(launch).toBeHidden();
});

test("3D picker opens before models, and a failed model can retry in place", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as any;
    w.originalFetch = window.fetch;
    w.earlyArt = [];
    // Observe requests without replacing fetch or changing their bodies.
    new PerformanceObserver(entries => {
      for (const entry of entries.getEntries()) {
        if (!/\.glb(\.gz)?$|\/assets\/(characters\/|ui\/splash_background\.png)/.test(entry.name)) continue;
        const ready = performance.getEntriesByName("kw-menu-ready")[0];
        if (!ready || entry.startTime < ready.startTime) w.earlyArt.push(entry.name);
      }
    }).observe({ type: "resource", buffered: true });
  });
  let fail = true;
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  let engines = 0;
  const individualTiles: string[] = [];
  page.on("request", request => {
    if (/\/assets\/world\/tiles\//.test(request.url())) individualTiles.push(request.url());
    if (/\.wasm(?:\.gz)?$/.test(request.url())) engines++;
  });
  const service = /\/operators\/service\.glb(?:\.gz)?$/;
  await page.route(service, async route => {
    if (!fail) return route.continue();
    await hold;
    await route.abort("failed");
  });
  const firstModel = page.waitForRequest(service, { timeout: 60_000 });
  await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
  const notice = page.locator("#model-retry");
  try {
    await firstModel;
    await expect(page.locator("#game-launch")).toBeHidden();
    await page.waitForFunction(() => (window as any).__kwtycoon_bridge?.elements.NextButton?.width);
    await expect(notice).toBeHidden();
    await expect(page.locator("#launch-meter")).toHaveAttribute("aria-valuenow", "100");
    await expect(page.locator(".launch-photos img")).toHaveCount(0);
  } finally {
    release();
  }
  await expect(notice).toBeVisible({ timeout: 30_000 });
  await expect(notice.getByRole("link", { name: "Play in 2D" })).toHaveAttribute("href", /mute=1&view=2d#play$/);
  expect(await page.evaluate(() => window.fetch === (window as any).originalFetch)).toBe(true);
  const loaded = page.waitForResponse(response => service.test(response.url()) && response.ok());
  fail = false;
  await notice.getByRole("button", { name: "Retry models" }).click();
  await loaded;
  await expect(notice).toBeHidden();
  expect(engines).toBe(1);
  if (await page.locator("#game-launch").getAttribute("data-boot")) {
    // The map loader can ask for maps/../tilesets/../world/tiles/...
    expect(individualTiles).toEqual([]);
  }
  expect(await page.evaluate(() => (window as any).earlyArt)).toEqual([]);
  expect(await page.evaluate(() => (window as any).__kwtycoon_bridge.app_state)).toBe("Playing");
});

test("a damaged gzip download falls back to the ordinary engine in 2D", async ({ page }) => {
  const requests: string[] = [];
  await page.route(/\.wasm\.gz$/, route => route.fulfill({
    body: "corrupt", contentType: "application/gzip", status: 200,
  }));
  page.on("request", r => {
    if (/\.(?:wasm|glb)(?:\.gz)?$/.test(r.url())) requests.push(r.url());
  });
  await page.goto("/?view=2d&mute=1#play", { waitUntil: "domcontentloaded" });
  await page.waitForFunction(() => (window as any).__kwtycoon_bridge?.elements.NextButton?.width,
    undefined, { timeout: 60_000 });
  await expect(page.locator("#game-launch")).toBeHidden({ timeout: 60_000 });
  const packed = await page.locator("#game-launch").getAttribute("data-packed");
  expect(requests.map(path => path.endsWith(".wasm.gz") ? "gzip" : path.split(".").pop()))
    .toEqual(packed === "gzip" ? ["gzip", "wasm"] : ["wasm"]);
  await expect(page.locator("canvas")).toBeFocused();
  expect(await page.evaluate(() => (window as any).__kwtycoon_bridge.perspective)).toBe(false);
});

test("a truncated 3D startup pack falls back to individual map files", async ({ page }) => {
  const requests: string[] = [];
  await page.route(/\/v2\/start-[a-f0-9]+\.bin(?:\.gz)?$/, route => {
    requests.push(route.request().url());
    return route.fulfill({ body: "bad", contentType: "application/octet-stream" });
  });
  const map = page.waitForResponse(r => /\/assets\/maps\/.*\.tmx$/.test(r.url()) && r.ok(),
    { timeout: 60_000 });
  await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
  await map;
  await page.waitForFunction(() => (window as any).__kwtycoon_bridge?.elements.NextButton?.width,
    undefined, { timeout: 60_000 });
  await expect(page.locator("#game-launch")).toBeHidden();
  if (await page.locator("#game-launch").getAttribute("data-boot")) {
    expect(requests.some(url => url.endsWith(".bin"))).toBe(true);
  }
});
