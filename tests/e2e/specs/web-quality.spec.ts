import { expect } from "@playwright/test";
import { bridge, test } from "../game";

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
