import { readFileSync } from "node:fs";
import { join } from "node:path";
import { inflateSync } from "node:zlib";
import { expect, type Page } from "@playwright/test";
import {
  test, IS_CI, bridge, log, logBridge, placeOnGrid, skipTutorial, tapElement, tapElementUntil,
  waitForBridge, waitForElement, waitForState, enterClassicLot, waitForFastDay, type BridgeState, type ElementRect,
} from "../game";

/**
 * Take a named debug screenshot. Skipped in CI to save time
 * (SwiftShader screenshots are slow and the artifacts are rarely useful).
 */
async function snap(page: Page, name: string): Promise<void> {
  if (IS_CI) return;
  try {
    await page.screenshot({
      path: test.info().outputPath(`${name}.png`),
      timeout: 30_000,
    });
  } catch {
    // Debug screenshots are non-essential; swallow timeout/render errors.
  }
}

// ── Test ─────────────────────────────────────────────────────────────

// A reload destroys the WASM heap, all Bevy entities and the previous bridge.
// Inspect the real save and use the same button as a returning player.
async function reloadCompany(page: Page, expected: BridgeState, day: number): Promise<void> {
  await expect.poll(() => page.evaluate(() =>
    ["a", "b"].some(slot => localStorage.getItem("kwtycoon.company." + slot)?.startsWith("KWT5:")),
  )).toBe(true);
  await page.reload({ waitUntil: "domcontentloaded" });
  await waitForElement(page, "Button_Continue company", 120_000);
  await snap(page, "return-home");
  await tapElementUntil(page, "Button_Continue company", "Reopen saved company", b =>
    !!b && b.app_state === "Playing" && !b.elements["Button_Continue company"] &&
    b.num_owned_sites === expected.num_owned_sites && b.day_number === day &&
    b.cash === expected.cash && !b.tutorial_step);
  // Continue restores the company before the camera attaches to the lot.
  // Release the pointer first and wait for the view without a second click.
  await expect.poll(async () => (await bridge(page))?.perspective).toBe(expected.perspective);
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

// A hybrid display can deliver a whole tap while the mouse stays on a
// different control. Do not move the mouse to the target or retry the tap.
async function touchOnce(page: Page, name: string) {
  const box = await waitForElement(page, name);
  await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
}

// The classic starter lot already has the Level 2 tool selected. A tool
// consumes Escape, so opening the pause menu takes a separate press.
async function pauseFromBuild(page: Page, tool: "ChargerL2" | "Sell") {
  expect(await bridge(page)).toMatchObject({
    perspective: false, app_state: "Playing", selected_build_tool: tool,
  });
  await page.keyboard.press("Escape");
  await expect.poll(async () => (await bridge(page))?.selected_build_tool,
    { timeout: 30_000 }).toBeNull();
  // An unintended pause would appear at the next Bevy state transition.
  await page.evaluate(() => new Promise<void>(resolve =>
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
  expect((await bridge(page))?.app_state).toBe("Playing");
  await page.keyboard.press("Escape");
  await waitForState(page, "Paused");
}

test.describe("Full gameplay flow", () => {
  test.setTimeout(480_000);

  test("a purchase keeps the previous save and survives another reload", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    const original = readFileSync(join(__dirname, "../../../src/save/tests/fixtures/first-street.kwt"), "utf8").trim();
    await page.goto("/?mute=1", { waitUntil: "domcontentloaded" });
    await page.evaluate(record => localStorage.setItem("kwtycoon.company.a", record), original);
    await page.goto("/?view=2d&mute=1#play", { waitUntil: "domcontentloaded" });
    await waitForElement(page, "Button_Continue company", 90_000);
    await tapElementUntil(page, "Button_Continue company", "Continue original company", b =>
      !!b && !b.elements["Button_Continue company"] && b.num_owned_sites === 1 && b.cash === 997_000);
    expect(await companyCopies(page)).toEqual([original, null]);
    await page.keyboard.press("Digit1");
    await placeOnGrid(page, "ChargerL2");
    const built = (await bridge(page))!;
    expect(built.cash).toBe(994_000);
    await expect.poll(() => companyCopies(page)).toEqual([original, expect.stringMatching(/^KWT5:4:/)]);
    const afterPurchase = await companyCopies(page);
    await reloadCompany(page, built, 1);
    expect(await companyCopies(page)).toEqual(afterPurchase);
  });

  test("3D transformer sale in overhead view preserves the correct refund on reload", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    const initial = (await bridge(page))!;
    expect(initial.perspective).toBe(true);
    await page.keyboard.press("Digit7");
    await placeOnGrid(page, "Transformer2500kVA");
    await page.keyboard.press("Escape");
    await expect.poll(async () => (await bridge(page))?.selected_build_tool,
      { timeout: 30_000 }).toBeNull();
    // The saved installation must keep its rating when the world is rebuilt.
    await reloadCompany(page, (await bridge(page))!, initial.day_number);
    await page.keyboard.press("F6");
    await expect.poll(async () => (await bridge(page))?.perspective,
      { timeout: 30_000 }).toBe(false);
    await page.keyboard.press("Minus");
    await tapElementUntil(page, "SaleHint_Transformer_0", "Sell 2500 kVA unit",
      b => b.cash > initial.cash - 175_000);
    const sold = (await bridge(page))!;
    expect(sold.cash).toBe(initial.cash - 87_500);
    expect(sold.elements.SaleHint_Transformer_0).toBeUndefined();
    await pauseFromBuild(page, "Sell");
    await tapElementUntil(page, "Button_Resume", "Resume overhead view", b => b.app_state === "Playing");
    await tapElementUntil(page, "Button_Back to 3D", "Return to the lot", b => b.perspective);
    await reloadCompany(page, (await bridge(page))!, initial.day_number);
    expect((await bridge(page))?.cash).toBe(sold.cash);
  });

  test("3D Ant resumes an authorized Marina repair before opening and pays for it once", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    // A current company checkpoint with $200 left and Ant 37% of the way through a $200 repair.
    const job = readFileSync(join(__dirname, "../../../src/save/tests/fixtures/marina-ant.kwt"), "utf8").trim();
    await page.goto("/?mute=1", { waitUntil: "domcontentloaded" });
    await page.evaluate(record => localStorage.setItem("kwtycoon.company.a", record), job);
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await waitForElement(page, "Button_Continue company", 120_000);
    const before = await companyCopies(page);
    await chooseAction(page, "New game", "Keep company");
    const replace = await waitForElement(page, "Button_Start new game");
    await page.mouse.move(replace.x + replace.width / 2, replace.y + replace.height / 2);
    await touchOnce(page, "Button_Keep company");
    await waitForElement(page, "Button_Continue company");
    expect(await companyCopies(page)).toEqual(before);
    await tapElementUntil(page, "Button_Continue company", "Resume Ant at bay 02", b =>
      !!b && !b.elements["Button_Continue company"] && b.num_owned_sites === 1 && b.day_number === 2);
    const latest = async () => {
      const records = (await companyCopies(page)).filter((s): s is string => !!s);
      const head = records.sort((a, b) => Number(b.split(":")[1]) - Number(a.split(":")[1]))[0];
      const snapshot = JSON.parse(inflateSync(Buffer.from(head.split(":")[3], "base64")).toString());
      const [, charger] = snapshot.equipment.chargers.find(
        ([, c]: [number, { id: string }]) => c.id === "chg_02");
      return { cash: snapshot.game.cash, time: snapshot.clock.game_time, charger };
    };
    const finished = {
      cash: 0, time: 0,
      charger: { current_fault: null, last_hero_service: "Ant", total_repair_opex: 200 },
    };
    await expect.poll(latest, { timeout: 90_000 }).toMatchObject(finished);
    await reloadCompany(page, (await bridge(page))!, 2);
    await waitForElement(page, "Button_Recall", 60_000);
    expect(await latest()).toMatchObject(finished);
  });

  test("a damaged copy falls back and two damaged copies need confirmation", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    await page.goto("/?view=2d#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await expect.poll(async () => (await companyCopies(page)).filter(Boolean).length).toBe(2);
    const initial = (await bridge(page))!;
    const before = await companyCopies(page);
    await page.keyboard.press("Digit1");
    await placeOnGrid(page, "ChargerL2");
    await expect.poll(() => companyCopies(page)).not.toEqual(before);
    const damaged = await page.evaluate(() => {
      const keys = ["kwtycoon.company.a", "kwtycoon.company.b"];
      const sequence = (key: string) => Number(localStorage.getItem(key)?.split(":")[1]);
      const head = sequence(keys[0]) > sequence(keys[1]) ? keys[0] : keys[1];
      localStorage.setItem(head, "KWT5:truncated");
      return keys.map(key => localStorage.getItem(key));
    });
    await reloadCompany(page, initial, 1);
    expect(await companyCopies(page)).toEqual(damaged);

    await page.evaluate(() => {
      for (const slot of ["a", "b"]) localStorage.setItem("kwtycoon.company." + slot, "KWT5:truncated");
    });
    await page.reload({ waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await pauseFromBuild(page, "ChargerL2");
    await waitForElement(page, "Button_Replace save...");
    await chooseAction(page, "Replace save...", "Replace");
    await chooseAction(page, "Cancel", "Replace save...");
    expect(await companyCopies(page)).toEqual(["KWT5:truncated", "KWT5:truncated"]);
    await chooseAction(page, "Replace save...", "Replace");
    await chooseAction(page, "Replace", "Save now");
    const fresh = (await bridge(page))!;
    await reloadCompany(page, fresh, 1);
    expect((await companyCopies(page)).every(s => s?.startsWith("KWT5:1:"))).toBe(true);
  });

  test("a full browser keeps both saves through retry and cancelling a new company", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    const copies = () => companyCopies(page);
    const press = (button: string, next: string) => chooseAction(page, button, next);
    await page.goto("/?view=2d#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await expect.poll(async () => (await copies()).filter(Boolean).length).toBe(2);
    const before = await copies();

    // Only simulate the storage failure. Purchases, retries, cancelling
    // replacement and reopening all go through normal game controls.
    await page.evaluate(() => {
      const write = Storage.prototype.setItem;
      Storage.prototype.setItem = function (key, value) {
        if (key.startsWith("kwtycoon.company.")) throw new DOMException("Full", "QuotaExceededError");
        write.call(this, key, value);
      };
      (window as any).restoreStorage = () => { Storage.prototype.setItem = write; };
    });
    await page.keyboard.press("Digit1");
    await placeOnGrid(page, "ChargerL2");
    const built = (await bridge(page))!;
    await pauseFromBuild(page, "ChargerL2");
    await waitForElement(page, "Button_Retry save");
    expect(await copies()).toEqual(before);
    await page.evaluate(() => (window as any).restoreStorage());
    await press("Retry save", "Save now");
    const saved = await copies();
    expect(saved).not.toEqual(before);

    await page.goto("/?view=2d", { waitUntil: "domcontentloaded" });
    await expect(page.locator("#hero .hero-desc")).not.toContainText(/challenge/i);
    await page.getByRole("button", { name: /RETURN TO GAME.*2D/ }).click();
    await waitForElement(page, "Button_Continue company", 90_000);
    await press("New game", "Keep company");
    await press("Keep company", "Continue company");
    expect((await bridge(page))!.elements["Button_Weekly challenge"]).toBeUndefined();
    expect(await copies()).toEqual(saved);
    await reloadCompany(page, built, 1);
  });

  test("3D filter practice knocks a section clean and reuses the element without a purchase", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    test.setTimeout(330_000);
    await page.goto("/?garage=1&dc=350&task=filter&mute=1#play", { waitUntil: "domcontentloaded" });
    await waitForElement(page, "Button_Knock left", 120_000);
    const before = (await bridge(page))!;
    expect(before.hud_hidden).toBe(true);
    const buy = Object.keys(before.elements).find(n => /^Button_New filter\s+·\s+\$38$/.test(n));
    expect(buy).toBeTruthy();
    await snap(page, "filter-practice");
    const tap = async (name: string) => {
      const button = "Button_" + name;
      await tapElementUntil(page, button, name, b => !!b?.hud_hidden && !b.elements[button]?.width);
      await waitForElement(page, "Button_Stow filter", 45_000);
    };
    // A badly clogged pleat needs a second or third hit. Only the
    // segment you hit should lose its button once it is clean.
    await tap("Knock left");
    expect((await bridge(page))!.elements["Button_Knock left"]).toBeTruthy();
    // Touch the projected left pleats on this fixed 844 × 390 viewport,
    // without holding. A slow frame can receive down and up together.
    for (let i = 0; i < 2 && (await bridge(page))!.elements["Button_Knock left"]; i++) {
      await page.touchscreen.tap(206, 158);
      await page.waitForFunction(() => {
        const b: BridgeState | undefined = (window as any).__kwtycoon_bridge;
        return b?.hud_hidden && (!b.elements["Button_Stow filter"]?.width ||
          !b.elements["Button_Knock left"]?.width);
      }, undefined, { timeout: 30_000, polling: 100 });
      await waitForElement(page, "Button_Stow filter", 45_000);
    }
    const section = (await bridge(page))!;
    expect(section.elements["Button_Knock left"]).toBeUndefined();
    expect(section.elements["Button_Knock center"]).toBeTruthy();
    expect(section.elements["Button_Knock right"]).toBeTruthy();
    await snap(page, "filter-partial");
    await tap("Sweep filter");
    const swept = (await bridge(page))!;
    expect(swept.elements["Button_Knock dust off"]).toBeUndefined();
    expect(swept.elements[buy!]).toBeTruthy();
    // Repeating the cleaning shortcuts must never select the paid part.
    await page.keyboard.press("Digit1");
    await page.keyboard.press("Digit2");
    await tapElementUntil(page, "Button_Stow filter", "Reuse the element",
      b => !!b?.hud_hidden && !b.elements["Button_Stow filter"]?.width);
    await waitForElement(page, "Button_Inspect cooling", 45_000);
    expect((await bridge(page))!.cash).toBeGreaterThanOrEqual(before.cash);
    expect(await companyCopies(page)).toEqual([null, null]);
  });

  test("3D station picker rents seven properties and revisits all eight after a reload", async ({ page }, info) => {
    test.skip(!["iphone-14-landscape", "desktop-chromium"].includes(info.project.name));
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await waitForElement(page, "Button_Choose station");
    const first = (await bridge(page))!;
    expect(first.perspective).toBe(true);
    expect(first.viewed_site_id).not.toBeNull();
    const properties = new Map([["First Street Station", first.viewed_site_id]]);
    let balance = first.cash;
    for (const [name, price] of [
      ["QuickCharge Express", 5_000],
      ["Central Fleet Plaza", 35_000],
      ["Scooter Alley", 28_000],
      ["Breakwater Marina", 26_000],
      ["Dirtworks Depot", 42_000],
      ["Frostpeak Resort", 30_000],
      ["Canal Street", 8_000],
    ] as const) {
      const review = "Button_Review " + name;
      await tapElement(page, "Button_Choose station", b => !!b.elements[review]?.width);
      await tapElement(page, review, b => !!b.elements["Button_Confirm rent"]?.width);
      expect((await bridge(page))!.cash).toBe(balance);
      await tapElement(page, "Button_Confirm rent", b =>
        b.perspective && b.num_owned_sites === properties.size + 1 && b.viewed_site_id !== null &&
        ![...properties.values()].includes(b.viewed_site_id));
      balance -= price;
      const rented = (await bridge(page))!;
      expect(rented.cash).toBe(balance);
      properties.set(name, rented.viewed_site_id);
    }

    // A fresh world must reconnect all eight map roots to the same company.
    await reloadCompany(page, (await bridge(page))!, 1);
    for (const [name, id] of properties) {
      const visit = "Button_Visit " + name;
      await tapElement(page, "Button_Choose station", b => !!b.elements[visit]?.width);
      await tapElement(page, visit, b => b.perspective && b.viewed_site_id === id);
      const station = (await bridge(page))!;
      expect(station.cash).toBe(balance);
      expect(station.num_owned_sites).toBe(properties.size);
      expect(station.perspective).toBe(true);
    }
  });

  for (const gesture of ["right-click", "touch"] as const) {
    test(`3D held ${gesture} runs before release and never leaves an order`, async ({ page, browserName }, info) => {
      const phone = info.project.name === "iphone-14-landscape";
      test.skip(!phone && info.project.name !== "desktop-chromium");
      test.skip(gesture === "touch" && (!phone || browserName !== "chromium"));
      await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
      await startClassicCompany(page);
      await tapElementUntil(page, "Button_Find hero", "Open Hero view",
        b => !!b.elements["Button_Back to map"]?.width);
      const before = (await bridge(page))!;
      expect(before.elements["Button_Recall"]?.width).toBeFalsy();
      const { width, height } = page.viewportSize()!;
      const start = { x: width / 2, y: height * 0.29 };
      const turn = { x: width * 0.63, y: height * 0.44 };
      // Playwright's high-level touchscreen API only sends a whole tap.
      const touch = gesture === "touch" ? await page.context().newCDPSession(page) : null;
      if (touch) {
        await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [start] });
      } else {
        await page.mouse.move(start.x, start.y);
        await page.mouse.down({ button: "right" });
      }
      try {
        // Recall only becomes available once the operator leaves the entrance.
        // This must happen without moving or releasing the pointer.
        await waitForElement(page, "Button_Recall", 30_000);
        if (touch) {
          await touch.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [turn] });
        } else {
          await page.mouse.move(turn.x, turn.y, { steps: 4 });
        }
        await snap(page, "hero-running");
      } finally {
        if (touch) {
          await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
          await touch.detach();
        } else {
          await page.mouse.up({ button: "right" });
        }
      }
      await page.evaluate(() => new Promise<void>(resolve =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
      const after = (await bridge(page))!;
      expect(after.elements["Button_Stop here"]?.width).toBeFalsy();
      expect(after.elements["Button_Recall"]?.width).toBeGreaterThan(0);
      expect(after.elements["Button_Back to map"]?.width).toBeGreaterThan(0);
      expect(after.cash).toBe(before.cash);
      await page.keyboard.press("Escape");
      await waitForElement(page, "Button_Find hero");
    });
  }

  test("3D navigation keeps the dragged bay under the pointer and the hero under control", async ({ page, browserName, isMobile }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    await snap(page, "navigation-start");
    await waitForElement(page, "Button_Find hero", 60_000);
    const before = (await bridge(page))!;
    expect(before.perspective).toBe(true);
    expect(before.elements["Button_Station operations"]?.width).toBeGreaterThan(0);
    expect(Object.keys(before.elements).some(k => k.startsWith("Button_Station RF"))).toBe(false);
    const frame = () => page.evaluate(() => new Promise<void>(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
    // Placement hints are the projections of actual, stationary charger pads.
    const center = (r: ElementRect) => ({ x: r.x + r.width / 2, y: r.y + r.height / 2 });
    const pads = Object.keys(before.elements).filter(k => k.startsWith("PlacementHint_Charger_"));
    const [pad, other] = pads;
    const from = center(before.elements[pad]);
    const dest = { x: from.x + 55, y: from.y + 28 };
    const separation = (b: BridgeState) => {
      const a = center(b.elements[pad]);
      const z = center(b.elements[other]);
      return Math.hypot(a.x - z.x, a.y - z.y);
    };
    const expectProjection = async (key: string, target: { x: number; y: number }) => {
      await expect.poll(async () => {
        const rect = (await bridge(page))?.elements[key];
        if (!rect?.width) return Infinity;
        const p = center(rect);
        return Math.hypot(p.x - target.x, p.y - target.y);
      }, { timeout: 15_000, message: `Waiting for ${key} at its projected position` }).toBeLessThan(2);
    };
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await frame();
    await page.mouse.move(dest.x, dest.y, { steps: 4 });
    await frame();
    await page.mouse.up();
    await frame();
    await expectProjection(pad, dest);
    const baseline = separation((await bridge(page))!);
    // Mobile WebKit does not send wheel events. Use the visible zoom
    // control there and test wheel anchoring in Chromium.
    const touchZoom = browserName === "webkit" && isMobile;
    const zoom = async (delta: number) => {
      if (!touchZoom) return page.mouse.wheel(0, delta);
      const tap = async (key: string) => {
        const p = center(await waitForElement(page, key));
        await page.touchscreen.tap(p.x, p.y);
      };
      await tap("Button_Camera");
      await tap("Button_Zoom in");
      await frame();
      await tap("Button_Camera");
      await expect.poll(async () => (await bridge(page))?.elements["Button_Zoom in"]?.width).toBeFalsy();
    };
    await zoom(-135);
    await expect.poll(async () => separation((await bridge(page))!), { timeout: 15_000 })
      .toBeGreaterThan(baseline * 1.1);
    if (!touchZoom) await expectProjection(pad, dest);
    await snap(page, "navigation-zoom");
    await page.keyboard.press("Home");
    // Browser animation callbacks can run before Bevy has applied Home
    // and laid out the moving hero button. Require the actual home position
    // before using the one tap that has to select the hero.
    await expectProjection("Button_Find hero", center(before.elements["Button_Find hero"]));
    const hero = center(await waitForElement(page, "Button_Find hero"));
    await page.touchscreen.tap(hero.x, hero.y);
    await waitForElement(page, "Button_Back to map");
    await snap(page, "navigation-hero");
    const portrait = center(await waitForElement(page, "Button_Hero portrait"));
    expect((await bridge(page))!.elements["Button_Group photo"]).toBeUndefined();
    await page.touchscreen.tap(portrait.x, portrait.y);
    await expect.poll(async () => (await bridge(page))?.hud_hidden, { timeout: 15_000 }).toBe(true);
    await frame();
    const viewport = page.viewportSize()!;
    await page.touchscreen.tap(viewport.width / 2, viewport.height / 2);
    await expect.poll(async () => (await bridge(page))?.hud_hidden, { timeout: 15_000 }).toBe(false);
    await waitForElement(page, "Button_Back to map");
    await page.keyboard.down("w");
    try {
      await waitForElement(page, "Button_Recall", 20_000);
    } finally {
      await page.keyboard.up("w");
    }
    await frame();
    await snap(page, "navigation-walk");
    await zoom(-68);
    await page.keyboard.press("e");
    await frame();
    expect((await bridge(page))!.elements["Button_Back to map"]?.width).toBeGreaterThan(0);
    await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Find hero");
    await frame();
    expect((await bridge(page))!.cash).toBe(before.cash);
    await snap(page, "navigation-return");

    // Build at the saved map projection. A shift-click on the cabinet
    // should send the hero there, without opening the inspector.
    await page.keyboard.press("Home");
    const key = "PlacementHint_Charger_0";
    await expectProjection(key, center(before.elements[key]));
    const bay = center(await waitForElement(page, key));
    await page.keyboard.press("Digit2");
    await expect.poll(async () => (await bridge(page))?.selected_build_tool,
      { timeout: 30_000 }).toBe("ChargerDCFC50");
    await frame(); // Let Build move the projected pads into its narrower viewport.
    await tapElementUntil(page, key, "Build 50 kW charger", b => !!b && b.cash < before.cash);
    expect((await bridge(page))?.cash).toBe(before.cash - 40_000);
    // Escape first puts down the placement tool, then closes Build.
    await page.keyboard.press("Escape");
    await expect.poll(async () => (await bridge(page))?.selected_build_tool,
      { timeout: 20_000 }).toBeNull();
    await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Find hero");
    await page.keyboard.press("Home");
    await frame();
    const built = (await bridge(page))!;
    await page.mouse.move(bay.x, bay.y);
    await page.keyboard.down("Shift");
    try {
      await page.mouse.down();
      await frame();
      await page.mouse.up();
      await waitForElement(page, "Button_Stop here", 20_000);
    } finally {
      await page.keyboard.up("Shift");
    }
    await waitForElement(page, "Button_Recall", 180_000);
    await frame();
    await snap(page, "navigation-posted");
    const posted = center(await waitForElement(page, "Button_Find hero"));
    await page.touchscreen.tap(posted.x, posted.y);
    const back = center(await waitForElement(page, "Button_Back to map"));
    await frame();
    await snap(page, "navigation-guard");
    await page.touchscreen.tap(back.x, back.y);
    await waitForElement(page, "Button_Find hero");
    expect((await bridge(page))!.cash).toBe(built.cash);
  });

  test("3D garage can leave a verified bay from the closed panel without buying a repair", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    test.setTimeout(540_000);
    // Start with a verified cabinet and an extended tray. Follow the same
    // way out a player would use after putting the original part back.
    await page.goto("/?garage=1&dc=350&task=filter&hero=ant&mute=1#play", { waitUntil: "domcontentloaded" });
    await waitForElement(page, "Button_Stow filter", 120_000);
    const before = (await bridge(page))!;
    const step = async (name: string, next: string) => {
      const button = "Button_" + name;
      await tapElementUntil(page, button, name, b => !!b?.hud_hidden && !b.elements[button]?.width);
      await waitForElement(page, "Button_" + next, 150_000);
    };
    await step("Leave repair", "Guide me out");
    expect((await bridge(page))!.elements["Button_Pack up & leave"]).toBeUndefined();
    await snap(page, "leave-tray");
    await step("Guide me out", "Stow filter");
    await step("Stow filter", "Latch cabinet door");
    await step("Latch cabinet door", "Pack up & leave");
    await snap(page, "leave-ready");
    await step("Keep repairing", "Go to panel");
    await step("Go to panel", "Open panel door");
    await snap(page, "leave-panel");
    await step("Leave repair", "Pack up & leave");
    await snap(page, "leave-confirm");
    await step("Resume job", "Open panel door");
    await page.keyboard.press("Escape");
    await waitForElement(page, "Button_Pack up & leave");
    await step("Pack up & leave", "Stop packing");
    await snap(page, "leave-progress");
    // One press must stop cleanup even across a change of animation.
    await tapElementUntil(page, "Button_Stop packing", "Stop packing",
      b => !!b?.hud_hidden && !!b.elements["Button_Leave repair"]?.width, 15_000);
    // The job must still be running under player control. Let the game
    // process the release before starting another press on slow WebGL frames.
    const stopped = (await bridge(page))!;
    await page.waitForFunction(at => {
      const b: BridgeState | undefined = (window as any).__kwtycoon_bridge;
      return !!b?.hud_hidden && b.game_time > at && !!b.elements["Button_Leave repair"]?.width;
    }, stopped.game_time, { timeout: 30_000 });
    await tapElementUntil(page, "Button_Leave repair", "Leave after stopping",
      b => !!b?.elements["Button_Pack up & leave"]?.width, 15_000);
    await page.keyboard.press("Enter");
    await waitForElement(page, "Button_Stop packing");
    // A second Enter during the animation must not undo the confirmation.
    await page.keyboard.press("Enter");
    // No more input. Wait for the walk back and barrier removal to finish.
    await page.waitForFunction(() => {
      const b: BridgeState | undefined = (window as any).__kwtycoon_bridge;
      return !!b && !b.hud_hidden && !b.elements["Button_Stop packing"];
    }, undefined, { timeout: 180_000 });
    const after = (await bridge(page))!;
    expect(after.perspective).toBe(true);
    expect(after.operating_expenses).toBe(before.operating_expenses);
    expect(after.cash).toBeGreaterThanOrEqual(before.cash);
    expect(await companyCopies(page)).toEqual([null, null]);
    await snap(page, "leave-station");
  });

  for (const { hero, setup, bill, prefix, scenario } of [
    { hero: "Doc", setup: "", bill: 475, prefix: "practice", scenario: "at the standard rate" },
    { hero: "Doc", setup: "watch=1&", bill: 537.50, prefix: "practice-watch", scenario: "with Doc watching" },
    { hero: "Ant", setup: "watch=1&", bill: 515, prefix: "practice-ant", scenario: "with Ant watching" },
    { hero: "Mallard", setup: "revisit=1&", bill: 600, prefix: "practice-mallard", scenario: "after Mallard worked here" },
  ]) {
    test(`3D garage practice returns to selling power after a fully delegated repair ${scenario}`, async ({ page }, info) => {
      test.skip(info.project.name !== "iphone-14-landscape");
      test.setTimeout(420_000);
      await page.goto(`/?garage=1&dc=350&hero=${hero.toLowerCase()}&${setup}mute=1#play`, { waitUntil: "domcontentloaded" });
      await waitForElement(page, "Button_Call technician", 120_000);
      const before = (await bridge(page))!;
      expect(before.hud_hidden).toBe(true);
      expect(before.elements[`Button_Repair as ${hero}`]?.width).toBeGreaterThan(0);
      const company = await companyCopies(page);
      await snap(page, `${prefix}-quote`);
      await tapElementUntil(page, "Button_Call technician", "Hand off the cabinet", b =>
        !!b && !b.hud_hidden && !!b.elements["Button_Hide technician progress"]?.width);
      const booked = (await bridge(page))!;
      expect(booked.elements["Button_Assist technician"]).toBeUndefined();
      expect(booked.operating_expenses).toBe(before.operating_expenses);
      expect(booked.cash).toBe(before.cash);
      if (setup === "watch=1&") {
        // The hero is already posted. View controls the camera only.
        await waitForElement(page, "Button_View operator");
      }
      await snap(page, `${prefix}-crew`);
      // Leave the worker to finish, even with the progress card dismissed.
      await tapElementUntil(page, "Button_Hide technician progress", "Close the work order", b =>
        !!b && !b.elements["Button_Hide technician progress"]);
      await waitForElement(page, "Button_Dismiss service update", 150_000);
      const paid = (await bridge(page))!;
      // This repair is the only operating expense in practice. Charging
      // and idle fees can both post while the crew is working.
      expect(paid.operating_expenses - before.operating_expenses).toBe(bill);
      const sales = paid.gross_revenue - before.gross_revenue;
      // Cash is an f32 at $650k. Check the bill exactly above and allow
      // for rounding in the displayed balance when reconciling the sale.
      expect(Math.abs(paid.cash - (before.cash - bill + sales))).toBeLessThan(0.10);
      expect(paid.perspective && !paid.hud_hidden).toBe(true);
      expect(paid.elements["Button_Hide technician progress"]).toBeUndefined();
      await snap(page, `${prefix}-invoice`);
      // The scheduled pickup and the first booking at the repaired cabinet
      // both pay. Generated traffic stays off until this handback succeeds.
      await page.waitForFunction(() => (window as any).__kwtycoon_bridge?.sessions_completed >= 2,
        undefined, { timeout: 150_000 });
      const sold = (await bridge(page))!;
      expect(sold.energy_kwh).toBeGreaterThanOrEqual(18.9);
      expect(sold.operating_expenses).toBe(paid.operating_expenses);
      expect(await companyCopies(page)).toEqual(company);
    });
  }

  test("3D service shift buys one site and reopens its repair on a cold start", async ({ page }, info) => {
    const desktop = info.project.name === "desktop-chromium";
    test.skip(!desktop && info.project.name !== "iphone-14-landscape");
    test.setTimeout(720_000);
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
    // Other bays keep trading during the quote and repair. Match any cash
    // movement to those sales, and catch both a purchase and a service fee.
    const expectNoSpend = (before: BridgeState, after: BridgeState) => {
      expect(after.operating_expenses).toBe(before.operating_expenses);
      const sales = after.gross_revenue - before.gross_revenue;
      expect(Math.abs(after.cash - before.cash - sales)).toBeLessThan(0.10);
    };
    await expect(page.locator("#nerd-curtain-tab")).toBeHidden();
    await waitForElement(page, "Button_Parts & costs");
    const hidden = (b: BridgeState, ...names: string[]) => {
      for (const name of names) expect(b.elements[name]?.width ?? 0, name).toBe(0);
    };
    const finishes = ["Button_Factory", "Button_Teal", "Button_Orange", "Button_Add swivel guide +$85"];
    hidden(opened, ...finishes, "Button_Customize cable", "Button_A · CCS1 · Cut");
    expect(opened.readings["Garage/CableA"]).toBe("Cut");
    expect(opened.readings["Garage/CableB"]).toMatch(/^\d+% wear$/);
    const first = Object.keys(opened.elements).find(n => /^Button_Repair as (Ant|Doc|Mallard)$/.test(n));
    expect(first).toBeTruthy();
    const repair = opened.elements[first!];
    const hire = opened.elements["Button_Call technician"];
    expect(repair.y + repair.height).toBeLessThanOrEqual(hire.y);
    expect(Math.abs(repair.x - hire.x)).toBeLessThan(2);
    expect(hire.y + hire.height).toBeLessThan(page.viewportSize()!.height);
    const back = opened.elements["Button_Back to station"];
    const hints = opened.elements["Button_Show hints"];
    expect(hints.width).toBeGreaterThan(0);
    expect(Math.abs(hints.y + hints.height / 2 - back.y - back.height / 2)).toBeLessThan(3);
    expect(hints.x).toBeGreaterThanOrEqual(back.x + back.width - 1);
    await snap(page, "service-first-choice");
    await tapElementUntil(page, "Button_Parts & costs", "Check cable options", b =>
      !!b?.elements["Button_A · CCS1 · Cut"]?.width && !!b.elements["Button_Customize cable"]?.width);
    const parts = (await bridge(page))!;
    expectNoSpend(opened, parts);
    hidden(parts, ...finishes, first!, "Button_Call technician", "Button_Show hints", "Button_Hide hints");
    expect(parts.readings["Garage/Parts"]).toBe("$350");
    const spare = Object.keys(parts.elements).find(n => n.startsWith("Button_B · CCS1 · "));
    expect(spare).toBeTruthy();
    await snap(page, "service-parts");
    await tapElementUntil(page, spare!, "Inspect the spare lead", b =>
      b?.readings["Garage/Lead"] === "Cable B parts");
    await tapElementUntil(page, "Button_A · CCS1 · Cut", "Return to the cut lead", b =>
      b?.readings["Garage/Lead"] === "Cable A parts");
    await tapElementUntil(page, "Button_Customize cable", "Review optional changes", b =>
      !!b && finishes.every(name => !!b.elements[name]?.width));
    hidden((await bridge(page))!, first!, "Button_Call technician", "Button_A · CCS1 · Cut");
    if (desktop) await page.keyboard.press("t");
    await tapElementUntil(page, "Button_Add swivel guide +$85", "Preview guide price", b =>
      !!b?.elements["Button_Remove swivel guide −$85"]?.width && b.readings["Garage/Parts"] === "$435");
    await snap(page, "service-customize");
    await tapElementUntil(page, "Button_Remove swivel guide −$85", "Restore the original quote", b =>
      !!b?.elements["Button_Add swivel guide +$85"]?.width && b.readings["Garage/Parts"] === "$350");
    await tapElementUntil(page, "Button_Back to parts", "Check the original selection", b =>
      !!b?.elements["Button_Back to quote"]?.width);
    await tapElementUntil(page, "Button_Back to quote", "Return to the choices", b =>
      !!b?.elements["Button_Parts & costs"]?.width && !!b.elements[first!]?.width);
    expectNoSpend(opened, (await bridge(page))!);
    const checkRepairHints = async () => {
      const show = await waitForElement(page, "Button_Show hints");
      const before = (await bridge(page))!;
      const step = ["Button_Bring cart to bay 04", "Button_Stop bookings"]
        .map(name => before.elements[name]).find(rect => rect?.width);
      expect(step).toBeTruthy();
      expect(show.y + show.height).toBeLessThanOrEqual(step!.y + 1);
      expect(step!.y - show.y - show.height).toBeLessThan(120);
      await snap(page, "service-first-step");
      if (desktop) {
        await tapElement(page, "Button_Show hints", b => !!b.elements["Button_Hide hints"]?.width);
      } else {
        await touchOnce(page, "Button_Show hints");
      }
      await waitForElement(page, "Button_Hide hints");
      hidden((await bridge(page))!, "Button_Show hints");
      await snap(page, "service-hints-on");
      if (desktop) {
        await page.keyboard.press("g");
      } else {
        await touchOnce(page, "Button_Hide hints");
      }
      await waitForElement(page, "Button_Show hints");
      const after = (await bridge(page))!;
      hidden(after, "Button_Hide hints");
      expectNoSpend(before, after);
    };
    if (desktop) {
      await page.keyboard.press("Enter");
      await page.waitForFunction(() => {
        const elements = (window as any).__kwtycoon_bridge?.elements;
        return elements?.["Button_Bring cart to bay 04"]?.width || elements?.["Button_Stop bookings"]?.width;
      });
      await checkRepairHints();
      return;
    }
    // Back out without dispatching. The regular station should offer the
    // exact same job, without an inspector or a second equipment purchase.
    await tapElementUntil(page, "Button_Back to station", "Return to lot", b =>
      !b?.hud_hidden && !!b?.elements["Button_Open service job"]?.width);
    const pin = await waitForElement(page, "Button_Locate bay 04");
    expect(pin.width).toBeGreaterThanOrEqual(30);
    await snap(page, "service-on-lot");
    await tapElementUntil(page, "Button_Open service job", "Reopen bay from station", b =>
      !!b?.hud_hidden && !!b.elements["Button_Parts & costs"]?.width);
    const dispatch = (await bridge(page))!;
    expectNoSpend(opened, dispatch);
    const names = Object.keys(dispatch.elements);
    const operator = names.find(n => /^Button_Repair as (Ant|Doc|Mallard)$/.test(n));
    const tech = names.find(n => /^Button_Call technician$/.test(n));
    expect(operator).toBeTruthy();
    expect(tech).toBeTruthy();
    expect(dispatch.elements[operator!].y).toBeLessThan(dispatch.elements[tech!].y);
    await snap(page, "service-options");
    const cart = "Button_Bring cart to bay 04";
    const isolation = "Button_Stop bookings";
    await tapElementUntil(page, operator!, "Choose hands-on operator repair", b =>
      !!b?.elements[cart]?.width || !!b?.elements[isolation]?.width, 90_000);
    await checkRepairHints();
    // A cart already parked at this bay goes straight to isolation.
    if ((await bridge(page))?.elements[cart]?.width) {
      await tapElementUntil(page, cart, "Bring parts cart to bay 04", b =>
        !!b?.hud_hidden && !b.elements[cart]?.width);
    }
    await waitForElement(page, isolation, 180_000);
    await page.keyboard.press("p");
    await waitForElement(page, "Button_Resume job");
    const paused = (await bridge(page))!.game_time;
    await tapElementUntil(page, "Button_Resume job", "Resume service", b =>
      !!b?.elements[isolation]?.width && b.game_time > paused);

    // Use the actual narrow-screen controls through a full isolation check.
    // A selection is reversible, and only the charger can report a result.
    const use = async (name: string, next: string) => {
      // Release the pointer as soon as the job accepts the action. In
      // software rendering a walk may last longer than a button press.
      await tapElementUntil(page, "Button_" + name, name, b =>
        !!b?.hud_hidden && !b.elements["Button_" + name]?.width);
      // A real route has 14 seconds of walking at the capped simulation
      // delta. SwiftShader may deliver fewer than one frame per second.
      await waitForElement(page, "Button_" + next, name.startsWith("Go to") ? 180_000 : 90_000);
    };
    await use("Stop bookings", "Place barriers");
    await use("Place barriers", "Clear barriers");
    await use("Go to panel", "Open panel door");
    await use("Open panel door", "Breaker 04");
    const directory = (await bridge(page))!.elements;
    expect(directory["Button_Test for voltage"]).toBeUndefined();
    expect(directory["Button_Breaker 05"]).toBeUndefined();
    const main = Object.keys(directory).find(n => /^Button_Main\s+·\s+All bays$/.test(n));
    expect(main).toBeTruthy();
    await tapElementUntil(page, main!, "Preview main", b =>
      !!b?.elements["Button_Switch off all bays"]?.width);
    await tapElementUntil(page, "Button_Row 1", "Preview row", b =>
      !!b?.elements["Button_Switch off row 1"]?.width);
    await tapElementUntil(page, "Button_Breaker 04", "Select bay 04", b =>
      !!b?.elements["Button_Switch off bay 04"]?.width);
    await snap(page, "service-breaker");
    await tapElementUntil(page, "Button_Close-up Z", "Inspect selected breaker", b =>
      !!b?.elements["Button_Full panel Z"]?.width);
    await use("Switch off bay 04", "Fit personal lock");
    await use("Fit personal lock", "Sign and attach tag");
    await use("Sign and attach tag", "Collect tag");
    await waitForElement(page, "Button_Full panel Z");
    await snap(page, "service-tag");
    await tapElementUntil(page, "Button_Full panel Z", "Return to full panel", b =>
      !!b?.elements["Button_Close-up Z"]?.width);
    expect((await bridge(page))!.elements["Button_Test for voltage"]).toBeUndefined();
    await use("Close panel door", "Open panel door");
    await use("Go to bay 04", "Test for voltage");
    await use("Test for voltage", "Test again");
    await snap(page, "service-verified");

    await use("Open service door", "Inspect cooling");
    await use("Inspect cooling", "Pull filter");
    await use("Pull filter", "Knock dust off");
    const intake = (await bridge(page))!;
    expect(Object.keys(intake.elements).some(key => /^Button_New filter\s+·\s+\$18$/.test(key))).toBe(true);
    await snap(page, "service-intake");
    await use("Knock dust off", "Sweep filter");
    await use("Sweep filter", "Stow filter");
    expect((await bridge(page))!.elements["Button_Knock dust off"]).toBeUndefined();
    await snap(page, "service-brushed");
    await use("Stow filter", "Rear power bay");
    await use("Rear power bay", "Open rear door");
    await use("Open rear door", "Lift module guard");
    await use("Lift module guard", "Lower module guard");
    await snap(page, "service-branches");
    await use("Lower module guard", "Close rear door");
    await use("Close rear door", "Inspect power rack");

    // A live day restarts at its morning checkpoint. J should find the
    // damaged charger without buying the site again or running the tutorial.
    await reloadCompany(page, opened, 1);
    await tapElementUntil(page, "Button_Service later", "Defer the damaged cable", b =>
      !!b?.elements["Button_Locate bay 03"]?.width && !b.elements["Button_Locate bay 04"]);
    // The occupied bay's filter was part of this company's purchase. No
    // special practice flag is needed, even after reloading the morning.
    await snap(page, "service-filter-notice");
    await tapElementUntil(page, "Button_Open service job", "Quote the intake job", b =>
      !!b?.hud_hidden && !!b.elements["Button_Air filter"]?.width);
    await snap(page, "service-filter-quote");
    await tapElementUntil(page, "Button_Cable", "Review cable costs", b =>
      !!b?.elements["Button_Parts & costs"]?.width && !b.elements.Button_Factory?.width);
    await tapElementUntil(page, "Button_Air filter", "Return to filter service", b =>
      !!b?.elements["Button_Air filter"]?.width && !b.elements["Button_Parts & costs"]?.width);
    expect((await bridge(page))?.cash).toBe(opened.cash);
    await tapElementUntil(page, "Button_Back to station", "Leave the quote", b =>
      !b?.hud_hidden && !!b?.elements["Button_Locate bay 03"]?.width);
    await tapElementUntil(page, "Button_Service later", "Defer the filter", b =>
      !!b?.perspective && !b.elements["Button_Open service job"] && !b.elements["Button_Locate bay 03"]);
    await page.keyboard.press("j");
    await waitForElement(page, "Button_Parts & costs");
    expect((await bridge(page))?.cash).toBe(opened.cash);
    expect((await bridge(page))?.hud_hidden).toBe(true);

    // Approve a contractor from the restored morning. The job should
    // survive the opening checkpoint and finish on the regular lot.
    await tapElementUntil(page, "Button_Call technician", "Delegate the cable job", b =>
      !!b && !b.hud_hidden && !!b.elements["Button_Hide technician progress"]?.width);
    expect((await bridge(page))?.cash).toBe(opened.cash);
    await snap(page, "service-contractor");
    await tapElementUntil(page, "StartDayButton", "Open with a hired crew", b => !!b && b.game_time > 0);
    await waitForElement(page, "Button_Dismiss service update", 150_000);
    const paid = (await bridge(page))!;
    expect(paid.hud_hidden).toBe(false);
    expect(paid.cash).toBeLessThan(opened.cash - 300);
    expect(paid.elements["Button_Hide technician progress"]).toBeUndefined();
    await snap(page, "service-contract-paid");
  });

  test("3D model recovery keeps the running company when a restart is cancelled", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    const service = /\/operators\/service\.glb(?:\.gz)?$/;
    await page.route(service, route => route.abort());
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await startClassicCompany(page);
    const notice = page.locator("#model-retry");
    await expect(notice).toBeVisible({ timeout: 30_000 });
    const original = await companyCopies(page);
    const prompt = page.waitForEvent("dialog", { timeout: 15_000 });
    const restart = notice.getByRole("link", { name: "Play in 2D" }).click();
    const dialog = await prompt;
    const warning = dialog.message();
    await dialog.dismiss();
    await restart;
    expect(warning).toContain("last save");
    await page.unroute(service);
    const recovered = page.waitForResponse(r => service.test(r.url()) && r.ok());
    await notice.getByRole("button", { name: "Retry models" }).click();
    await recovered;
    await expect(notice).toBeHidden();
    expect((await bridge(page))?.perspective).toBe(true);
    expect(await companyCopies(page)).toEqual(original);
  });

  test("3D picker keeps its cards visible and loads only the chosen operator", async ({ page }, info) => {
    test.skip(info.project.name !== "iphone-14-landscape");
    const requested: string[] = [];
    const figure = /\/operators\/(ant|doc|mallard)\.glb(?:\.gz)?$/;
    page.on("request", request => {
      const name = new URL(request.url()).pathname.match(figure)?.[1];
      if (name) requested.push(name);
    });
    // The next selection and Continue must work even with a slow model.
    let resume!: () => void;
    const waiting = new Promise<void>(resolve => { resume = resolve; });
    await page.route(/\/operators\/ant\.glb(?:\.gz)?$/, async route => {
      await waiting;
      await route.continue();
    });
    await page.goto("/?mute=1#play", { waitUntil: "domcontentloaded" });
    await waitForElement(page, "NextButton", 120_000);
    const chosen = (kind: string) => (b: BridgeState) => b.readings["Operator/" + kind] === "Selected";
    const cards = ["Antonia Watts", "Mallard McCharge", "Doc Volt Raccoon"].map(n => "Button_Choose " + n);
    const opening = (await bridge(page))!;
    expect(opening.elements["Button_Rotate models"]).toBeUndefined();
    expect(chosen("Raccoon")(opening)).toBe(true);
    await expect.poll(() => [...requested], { timeout: 60_000 }).toEqual(["doc"]);
    const monitor = await page.evaluateHandle(names => {
      const tracker = { missing: 0, frames: 0, active: true };
      function check() {
        if (!tracker.active) return;
        const view = (window as any).__kwtycoon_bridge;
        const badges = Object.keys(view.readings).filter(k => k.startsWith("Operator/"));
        if (badges.length !== 1 || names.some(n => !view.elements[n]?.width)) tracker.missing++;
        tracker.frames++;
        requestAnimationFrame(check);
      }
      check();
      return tracker;
    }, [...cards, "NextButton"]);
    try {
      await tapElementUntil(page, "Button_Next operator", "Step once", chosen("Ant"));
      await expect.poll(() => [...requested]).toEqual(["doc", "ant"]);
      const doc = await waitForElement(page, cards[2]!);
      await page.mouse.move(doc.x + doc.width / 2, doc.y + doc.height / 2);
      await touchOnce(page, cards[1]!);
      await expect.poll(async () => chosen("Mallard")((await bridge(page))!)).toBe(true);
      await expect.poll(() => [...requested]).toEqual(["doc", "ant", "mallard"]);
      await page.keyboard.press("ArrowLeft");
      await expect.poll(async () => chosen("Ant")((await bridge(page))!)).toBe(true);
      const current = (await bridge(page))!;
      for (const key of cards) expect(current.elements[key]).toEqual(opening.elements[key]);
      const counts = await monitor.evaluate(m => { m.active = false; return m; });
      expect(counts.frames).toBeGreaterThan(1);
      expect(counts.missing).toBe(0);
      expect(requested.filter(n => n === "ant")).toHaveLength(1);
      await tapElementUntil(page, "NextButton", "Continue during download", b => !!b.elements.StartButton?.width);
    } finally {
      resume();
    }
    await page.keyboard.press("Escape");
    await waitForElement(page, "NextButton", 60_000);
    expect(chosen("Ant")((await bridge(page))!)).toBe(true);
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
      if (/\.wasm(?:\.gz)?$/.test(path)) wasm.push(request.url());
      // Headless Chromium mutes speakers by itself. Check that opening the
      // station in an automated game never starts a music request either.
      if (path.includes("/sounds/score/")) failures.push(path);
    });
    page.on("console", msg => {
      if (/%cERROR%c/i.test(msg.text())) {
        failures.push(msg.text());
      }
    });
    page.on("response", response => {
      const path = new URL(response.url()).pathname;
      if (/\.glb(?:\.gz)?$/.test(path)) models.add(path);
      if (path.includes("/v2/") && !response.ok()) failures.push(path);
    });
    await page.goto("/", { waitUntil: "domcontentloaded" });
    expect(models.size).toBe(0);
    expect(wasm).toHaveLength(0);
    await expect(page.locator("#nerd-curtain-tab")).toBeHidden();
    await page.getByRole("button", { name: /PLAY NOW.*3D/ }).click({ timeout: 60_000 });
    await waitForElement(page, "NextButton", 120_000);
    expect(wasm).toHaveLength(1);
    await tapElementUntil(page, "NextButton", "Choose operator", b => !!b?.elements.StartButton?.width);
    await tapElementUntil(page, "StartButton", "Open tutorial", b => !!b?.tutorial_step);
    await tapElementUntil(page, "TutorialSkipButton", "Enter lot", b => !!b?.perspective && !b.tutorial_step);
    await expect.poll(() => [...models].filter(m => /\/operators\/(ant|doc|mallard)\./.test(m)),
      { timeout: 60_000 }).toHaveLength(1);
    const initial = (await bridge(page))!;
    await page.keyboard.press("Digit1");
    await expect.poll(async () => (await bridge(page))?.selected_build_tool, { timeout: 30_000 }).toBe("ChargerL2");
    await tapElementUntil(page, "PlacementHint_Charger_0", "Place Level 2", b => !!b && b.cash < initial.cash);
    expect((await bridge(page))?.cash).toBe(initial.cash - 3_000);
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
    await enterClassicLot(page);
    expect((await bridge(page))?.perspective).toBe(false);
    expect(perspectiveAssets).toEqual([]);
    await logBridge(page, "Tutorial skipped");

    // ── 4. Place a charger ─────────────────────────────────────────
    await tapElementUntil(
      page,
      "BuildTool_ChargerL2",
      "Select charger tool",
      (b) => b?.selected_build_tool === "ChargerL2",
    );

    await placeOnGrid(page, "ChargerL2");

    // ── 5. Place a transformer ─────────────────────────────────────
    await page.keyboard.press("Digit5");
    await placeOnGrid(page, "Transformer500kVA");

    // ── 6. Start day and wait for the clock ─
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
    const retina = testInfo.project.use.deviceScaleFactor === 2;
    await waitForFastDay(page, retina);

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
    await tapElement(page, "NavButton_Rent", b => !!b.elements.CarouselButton_Next?.width);
    await snap(page, "14-locations-panel");

    // Both controls move with UI scale and the selected property's copy.
    // Require a single press on the real controls, including after a reload.
    const initialIndex = (await bridge(page))!.carousel_index;
    await tapElement(page, "CarouselButton_Next", b => b.carousel_index === initialIndex + 1);
    await waitForElement(page, "RentSiteButton", 15_000);
    await snap(page, "15-location-2");

    const firstSiteId = day2State!.viewed_site_id;
    await tapElement(page, "RentSiteButton", b =>
      b.num_owned_sites === 2 && b.viewed_site_id !== null && b.viewed_site_id !== firstSiteId);
    const afterBuy = await bridge(page);
    expect(afterBuy!.num_owned_sites).toBe(2);
    expect(afterBuy!.cash).toBeLessThan(day2State!.cash);
    log(`Bought location 2: sites=${afterBuy!.num_owned_sites} cash=${afterBuy!.cash.toFixed(0)} viewed=${afterBuy!.viewed_site_id}`);
    await snap(page, "16-bought-location-2");

    // ── 17. Verify purchase and new site view ───────────────────────
    expect(afterBuy!.viewed_site_id).not.toBe(firstSiteId);
    log(`Verified: 2 sites owned, viewing new site (id=${afterBuy!.viewed_site_id})`);
    await snap(page, "17-verified");

    if (testInfo.project.name === "iphone-14-landscape") {
      await reloadCompany(page, afterBuy!, 2);
    }

    // A tab must survive the ordinary account refreshes during play.
    // Visit both lots without purchasing or repricing the second one.
    for (const [tab, id] of [
      ["SiteTab_0", firstSiteId],
      ["SiteTab_1", afterBuy!.viewed_site_id],
    ] as const) {
      await tapElement(page, tab, b => b.viewed_site_id === id);
      const station = (await bridge(page))!;
      expect(station.cash).toBe(afterBuy!.cash);
      expect(station.num_owned_sites).toBe(2);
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
    await placeOnGrid(page, "ChargerL2");
    await expect.poll(() => companyCopies(page)).not.toEqual(opening);
    const first = await companyCopies(page);
    const balance = (await bridge(page))!.cash;
    await pauseFromBuild(page, "ChargerL2");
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
    await placeOnGrid(other, "ChargerL2");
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
