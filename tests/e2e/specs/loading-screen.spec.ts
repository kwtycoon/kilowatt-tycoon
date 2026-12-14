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
  await page.route("**/*.wasm", async route => {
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
  } finally {
    release();
  }
  await expect(launch.getByRole("button", { name: "Try again" })).toBeVisible();
  await expect(launch.getByRole("progressbar")).toBeHidden();
  await page.goBack();
  await expect(page.locator("#splash-page")).toBeVisible();
  await expect(launch).toBeHidden();
});

test("3D waits for the operator models and offers a working 2D fallback", async ({ page }) => {
  // gameplay-flow covers the successful 3D handoff. Break a real model
  // request here, then finish starting the game via the smaller download.
  await page.addInitScript(() => { (window as any).originalFetch = window.fetch; });
  let release!: () => void;
  const hold = new Promise<void>(resolve => { release = resolve; });
  await page.route("**/operators/mallard.glb", async route => {
    await hold;
    await route.abort("failed");
  });
  await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
  const launch = page.locator("#game-launch");
  try {
    await page.waitForFunction(() => (window as any).__kwtycoon_bridge?.app_state === "Loading",
      undefined, { timeout: 60000 });
    await expect(launch).toBeVisible();
    await expect(page.locator("#nerd-curtain-tab")).toBeHidden();
    await expect(page.locator("#launch-status")).toContainText("3D");
    const progress = Number(await launch.getByRole("progressbar").getAttribute("aria-valuenow"));
    expect(progress).toBeGreaterThan(0);
    expect(progress).toBeLessThan(100);
  } finally {
    release();
  }
  await expect(launch.getByRole("button", { name: "Try again" })).toBeVisible();
  expect(await page.evaluate(() => window.fetch === (window as any).originalFetch)).toBe(true);
  await launch.getByRole("link", { name: "Play in 2D" }).click();
  await expect(page).toHaveURL(/mute=1&view=2d#play$/);
  await expect(launch).toBeHidden({ timeout: 60000 });
  await expect(page.locator("canvas")).toBeFocused();
  expect(await page.evaluate(() => window.fetch === (window as any).originalFetch)).toBe(true);
  expect(await page.evaluate(() => (window as any).__kwtycoon_bridge.app_state)).toBe("Playing");
  expect(await page.evaluate(() => (window as any).__kwtycoon_bridge.perspective)).toBe(false);
  await expect(page.locator("#launch-meter")).toHaveAttribute("aria-valuenow", "100");
  await expect(launch.locator(".launch-photos img")).toHaveCount(0);
});
