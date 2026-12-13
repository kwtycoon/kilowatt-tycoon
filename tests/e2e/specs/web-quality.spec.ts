import { expect } from "@playwright/test";
import { bridge, openServiceShift, test, waitForElement } from "../game";

test("low quality keeps tablet touch targets aligned at 1x after resize", async ({ page }, info) => {
  test.skip(info.project.name !== "ipad-air-landscape-retina");
  await page.goto("/?quality=low&mute=1#play", { waitUntil: "domcontentloaded" });
  const canvas = page.locator("body > canvas");
  const checkSize = async () => {
    const { width, height } = page.viewportSize()!;
    await expect.poll(() => canvas.evaluate((c: HTMLCanvasElement) => {
      const box = c.getBoundingClientRect();
      const gl = c.getContext("webgl2")!;
      return [devicePixelRatio, Math.round(box.width), Math.round(box.height),
        gl.drawingBufferWidth, gl.drawingBufferHeight];
    }), { timeout: 30_000 }).toEqual([2, width, height, width, height]);
  };
  const tap = async (id: string) => {
    const box = await waitForElement(page, id);
    await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
  };

  await waitForElement(page, "NextButton", 90_000);
  await checkSize();
  await tap("NextButton");
  const before = await waitForElement(page, "StartButton");
  await page.setViewportSize({ width: 1024, height: 720 });
  await checkSize();
  await expect.poll(async () => (await waitForElement(page, "StartButton")).x)
    .toBeLessThan(before.x);
  await tap("StartButton");
  await waitForElement(page, "TutorialSkipButton");
  await expect.poll(async () => (await bridge(page))?.perspective).toBe(true);
  await expect.poll(async () => (await bridge(page))?.light_clusters).toEqual([1, 1, 1]);
});

for (const mode of ["1", "film"]) {
  for (const full of [false, true]) {
    test(`Dirtworks ${mode} loads ${full ? "full" : "quick"} art`, async ({ page }, info) => {
      test.skip(info.project.name !== "iphone-14-landscape");
      const paths: string[] = [];
      page.on("response", response => {
        if (response.ok()) paths.push(new URL(response.url()).pathname);
      });
      await page.goto(`/?dirtworks=${mode}&mute=1${full ? "&quality=full" : ""}#play`,
        { waitUntil: "domcontentloaded" });
      await expect(page.locator("#game-launch")).toBeHidden({ timeout: 120_000 });
      const staged = await page.locator("#game-launch").getAttribute("data-full");
      const root = full && staged ? `/${staged}` : "";
      const art = root + "/v2/art/";
      await expect.poll(() => paths.some(p => p.startsWith(art + "operators/ant.glb")),
        { timeout: 90_000 }).toBe(true);
      await expect.poll(() => paths.some(p => p.startsWith(art + "people/") && p.includes(".glb")),
        { timeout: 90_000 }).toBe(true);
      if (full) {
        expect(paths).toContain(art + "lighting/albedo.jpg");
        expect(paths).toContain(art + "lighting/street-diffuse.ktx2");
        if (staged) expect(paths.filter(p => p.startsWith("/v2/art/") && p.includes(".glb"))).toEqual([]);
      } else {
        expect(paths.filter(p => p.startsWith("/full/"))).toEqual([]);
      }
      expect((await bridge(page))!.perspective).toBe(true);
      expect(await page.evaluate(() => localStorage.getItem("kwtycoon.company.a"))).toBeNull();
    });
  }
}

test("Garage lighting avoids screen tiles on touch displays at native resolution", async ({
  page, deviceScaleFactor, hasTouch,
}, info) => {
  test.skip(!["ipad-air-landscape-retina", "desktop-chromium"].includes(info.project.name));
  // Match the reported 1280 × 648 drawing buffer. Software WebGL can draw a
  // clean frame even with the 18 × 9 light grid that flashed on the tablet.
  const scale = deviceScaleFactor ?? 1;
  await page.setViewportSize({ width: 1280 / scale, height: 648 / scale });
  if (hasTouch) {
    // Some touch browsers expose a coarse pointer but zero touch points.
    await page.addInitScript(() => Object.defineProperty(navigator, "maxTouchPoints", { value: 0 }));
  }
  await openServiceShift(page);
  await expect.poll(() => page.locator("body > canvas").evaluate((canvas: HTMLCanvasElement) => {
    const gl = canvas.getContext("webgl2")!;
    return [gl.drawingBufferWidth, gl.drawingBufferHeight];
  })).toEqual([1280, 648]);
  const clusters = async () => (await bridge(page))?.light_clusters;
  if (hasTouch) {
    await expect.poll(clusters).toEqual([1, 1, 1]);
  } else {
    await expect.poll(async () => (await clusters())?.[0]).toBeGreaterThan(1);
  }
});
