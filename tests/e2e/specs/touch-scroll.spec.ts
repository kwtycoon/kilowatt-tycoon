import { expect, type Page } from "@playwright/test";
import {
  test, IS_CI, bridge, log, placeOnGrid, skipTutorial, tapElement, tapElementUntil,
  waitForBridge, waitForElement, waitForState, waitForStateWithLogs,
} from "../game";

// ── Drag gesture helper ─────────────────────────────────────────────

/**
 * Perform a pointer drag via Playwright's trusted mouse API.
 *
 * The scroll system reads from GamePointer (unified mouse/touch), so mouse
 * events work for both desktop and tablet testing.  Each step pauses long
 * enough for at least one Bevy frame to observe the position change.
 */
async function pointerDrag(
  page: Page,
  startX: number,
  startY: number,
  endX: number,
  endY: number,
  steps = 10,
  stepDelayMs = 80,
): Promise<void> {
  await page.mouse.move(startX, startY);
  await page.mouse.down();
  await page.waitForTimeout(stepDelayMs);

  for (let i = 1; i <= steps; i++) {
    const t = i / steps;
    const cx = startX + (endX - startX) * t;
    const cy = startY + (endY - startY) * t;
    await page.mouse.move(cx, cy);
    await page.waitForTimeout(stepDelayMs);
  }

  await page.mouse.up();
}

// ── Test ─────────────────────────────────────────────────────────────

test.describe("Touch scroll on iPad", () => {
  test.setTimeout(480_000);

  test("day summary expanded view scrolls with single-finger touch drag", async ({
    page,
  }, testInfo) => {
    const vp = page.viewportSize()!;
    log(`Viewport: ${vp.width}×${vp.height}  project=${testInfo.project.name}  CI=${IS_CI}`);

    // This test exercises touch scrolling which needs a tablet-sized viewport.
    if (vp.width < 1000) {
      test.skip();
      return;
    }

    // Exercise the direct link. The expandable report belongs to the classic UI.
    await page.goto("/?view=2d#play", { waitUntil: "domcontentloaded", timeout: 60_000 });

    await expect(page.locator("canvas")).toBeAttached({ timeout: 60_000 });
    await page.locator("canvas").click({ position: { x: 10, y: 10 }, force: true });
    await page.waitForTimeout(500);
    await waitForBridge(page, 60_000);
    log("Bridge ready");

    // ── 2. Character setup ────────────────────────────────────────
    await waitForElement(page, "NextButton", 60_000);
    await tapElement(page, "NextButton");
    await page.waitForTimeout(500);
    await page.keyboard.press("Enter");
    await page.waitForTimeout(1_000);

    // ── 3. Skip tutorial ──────────────────────────────────────────
    await waitForState(page, "Playing", 30_000);
    await page.waitForTimeout(500);
    await skipTutorial(page);
    log("Tutorial skipped");

    // ── 4. Place charger ──────────────────────────────────────────
    await tapElementUntil(
      page,
      "BuildTool_ChargerL2",
      "Select charger tool",
      (b) => b?.selected_build_tool === "ChargerL2",
    );

    await placeOnGrid(page, "ChargerL2");

    // ── 5. (Transformer skipped — L2 doesn't require one for validation)

    // ── 6. Start day, fast speed, wait for DayEnd ────────────────
    await tapElementUntil(
      page,
      "StartDayButton",
      "Start day",
      (b) => b != null && b.game_time > 0,
    );
    await tapElement(page, "SpeedButton_Fast");
    log("Day started at fast speed");

    // On DPR 2 SwiftShader, the simulation's per-frame time cap can
    // leave a fast day at 19:00 after 340 s. Still require real DayEnd.
    const retina = testInfo.project.use.deviceScaleFactor === 2;
    if (retina) test.setTimeout(780_000);
    await waitForStateWithLogs(page, "DayEnd", retina ? 560_000 : 240_000, 10_000);
    log("Reached DayEnd state");

    // ── 7. Expand KPI section ────────────────────────────────────
    await tapElement(page, "KpiToggleButton");
    await page.waitForTimeout(1_000);
    log("Tapped KPI toggle to expand");

    // Shrink viewport height so the expanded content overflows the scroll area.
    // On large tablets the day-1 report fits without scrolling; a shorter
    // viewport reliably forces overflow, matching real-world scenarios with
    // more chargers and richer data.
    const originalVp = page.viewportSize()!;
    await page.setViewportSize({ width: originalVp.width, height: 500 });
    // The browser resizes first. On software GPUs the Bevy report can keep
    // its old height for several seconds, putting the drag outside the canvas.
    await page.waitForFunction(() => {
      const canvas = document.querySelector("canvas");
      const rect = (window as any).__kwtycoon_bridge?.elements?.DayEndScrollBody;
      return canvas?.height === innerHeight * devicePixelRatio && rect?.height > 0 &&
        rect.y + rect.height <= innerHeight;
    }, undefined, { timeout: 45_000 });

    // Re-fetch scroll body rect after resize — layout coordinates have shifted.
    const scrollRect = await waitForElement(page, "DayEndScrollBody", 10_000);
    log(`Scroll body rect: x=${scrollRect.x.toFixed(0)} y=${scrollRect.y.toFixed(0)} w=${scrollRect.width.toFixed(0)} h=${scrollRect.height.toFixed(0)}`);

    // ── 8. Record initial scroll position ────────────────────────
    const before = await bridge(page);
    const scrollBefore = before?.day_end_scroll_y ?? 0;
    log(`Scroll position before touch drag: ${scrollBefore}`);

    // ── 9. Perform pointer drag (scroll down) ─────────────────────
    // Drag from lower region upward (finger/mouse up = content scrolls down).
    // Use longer step delays so slow CI frames (>1s) actually see movement
    // across multiple frames.
    const cx = scrollRect.x + scrollRect.width / 2;
    const dragStartY = scrollRect.y + scrollRect.height * 0.7;
    const dragEndY = scrollRect.y + scrollRect.height * 0.2;

    await pointerDrag(page, cx, dragStartY, cx, dragEndY, 10, IS_CI ? 300 : 80);
    log("Pointer drag complete");

    // Poll for scroll change — in CI the scroll update may be delayed.
    let scrollAfter = scrollBefore;
    const scrollDeadline = Date.now() + 10_000;
    while (Date.now() < scrollDeadline) {
      await page.waitForTimeout(500);
      const s = await bridge(page);
      scrollAfter = s?.day_end_scroll_y ?? 0;
      if (scrollAfter > scrollBefore) break;
    }
    log(`Scroll position after touch drag: ${scrollAfter}`);

    // ── 10. Verify scroll position changed ───────────────────────
    expect(scrollAfter).toBeGreaterThan(scrollBefore);
    log(`Touch scroll verified: ${scrollBefore.toFixed(1)} → ${scrollAfter.toFixed(1)}`);
  });
});
