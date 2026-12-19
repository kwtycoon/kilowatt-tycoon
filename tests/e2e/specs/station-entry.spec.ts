import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { placeOnGrid, tapElement, test, waitForElement } from "../game";

for (const resume of [false, true]) {
  test(`3D ${resume ? "Continue" : "new company"} can build before any model arrives`, async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    if (resume) {
      const save = readFileSync(join(__dirname, "../../../src/save/tests/fixtures/first-street.kwt"), "utf8").trim();
      await page.addInitScript(data => localStorage.setItem("kwtycoon.company.a", data), save);
    }
    // Even indefinitely slow models and station art must leave the cash,
    // projected pad targets and build tools available.
    let release!: () => void;
    const blocked = new Promise<void>(resolve => { release = resolve; });
    const held = new Set<string>();
    await page.route(/(?:\.glb|\/station-[a-f0-9]+\.bin)(?:\.gz)?$/, async route => {
      held.add(route.request().url());
      await blocked;
      await route.continue();
    });
    try {
      await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
      const action = resume ? "Button_Continue company" : "NextButton";
      await waitForElement(page, action, 120_000);
      if (resume) {
        await tapElement(page, action, b => b.perspective && !b.elements[action] && b.cash === 997_000);
      } else {
        await tapElement(page, action, b => !!b.elements.StartButton?.width);
        await tapElement(page, "StartButton", b => !!b.tutorial_step && b.perspective);
        await tapElement(page, "TutorialSkipButton", b => !b.tutorial_step);
      }
      // The fleet queue yields to the chosen operator. Waiting for a
      // vehicle here would require releasing the operator first.
      await expect.poll(() => [...held].some(path =>
        /\/operators\/(ant|doc|mallard)\.glb/.test(path))).toBe(true);
      const station = await page.locator("#game-launch").getAttribute("data-station");
      if (station) {
        await expect.poll(() => [...held].some(url => url.includes(station))).toBe(true);
      }
      // Pads also exist as camera landmarks before Build opens. Wait
      // for the selected tool's projection before sending the one press.
      await page.keyboard.press("Digit1");
      await placeOnGrid(page, "ChargerL2");
    } finally {
      release();
    }
  });
}
