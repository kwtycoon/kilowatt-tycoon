import { defineConfig, devices } from "@playwright/test";

const BASE_URL = process.env.BASE_URL ?? "http://127.0.0.1:8080";

// How long to wait for the WASM module to initialise and render the splash page.
const WASM_LOAD_TIMEOUT_MS = 60_000;
// Keep software rendering as the portable default. Local macOS runs can
// exercise real GPU rendering or cross-check the same phone flows on WebKit.
const mode = process.env.KW_E2E_MODE ?? "swiftshader";
if (!["swiftshader", "metal", "webkit"].includes(mode)) {
  throw new Error("KW_E2E_MODE must be swiftshader, metal or webkit");
}
const webglArgs = [
  "--use-gl=angle",
  "--enable-webgl",
  "--mute-audio",
  ...(mode === "metal"
    ? ["--use-angle=metal", "--enable-gpu", "--disable-software-rasterizer"]
    : ["--use-angle=swiftshader", "--ignore-gpu-blocklist"]),
];

const phone = {
  name: "iphone-14-landscape",
  use: {
    ...devices["iPhone 14"],
    browserName: mode === "webkit" ? "webkit" : "chromium",
    viewport: { width: 844, height: 390 },
    // DPR 1 avoids physical/logical pixel mismatches in headless automation.
    deviceScaleFactor: 1,
  },
} as const;

export default defineConfig({
  testDir: "./specs",
  timeout: WASM_LOAD_TIMEOUT_MS * 2,
  expect: {
    timeout: 10_000,
    toMatchSnapshot: { maxDiffPixelRatio: 0.02 },
  },
  fullyParallel: true,
  workers: process.env.CI ? 1 : undefined,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? "github" : "list",
  use: {
    baseURL: BASE_URL,
    actionTimeout: 15_000,
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
    launchOptions: mode === "webkit" ? {} : { args: webglArgs },
  },

  projects: mode === "webkit" ? [phone] : [
    // --- Desktop (local iteration only, skipped in CI) ---
    // The 1440x900 viewport is too large for SwiftShader in CI, causing
    // day-end transition timeouts. Mobile/tablet viewports cover the
    // same code paths with faster rendering.
    ...(process.env.CI ? [] : [{
      name: "desktop-chromium",
      use: {
        browserName: "chromium" as const,
        viewport: { width: 1440, height: 900 },
        deviceScaleFactor: 1,
      },
    }]),

    // --- Phones (landscape) ---
    phone,
    {
      name: "pixel-7-landscape",
      use: {
        ...devices["Pixel 7"],
        browserName: "chromium",
        viewport: { width: 915, height: 412 },
        // DPR 1 avoids physical/logical pixel mismatches in headless automation.
        deviceScaleFactor: 1,
      },
    },

    // --- Tablets (landscape) ---
    {
      name: "ipad-air-landscape",
      use: {
        ...devices["iPad (gen 7) landscape"],
        browserName: "chromium",
        viewport: { width: 1180, height: 820 },
        // DPR 1 avoids physical/logical pixel mismatches in headless automation.
        deviceScaleFactor: 1,
      },
    },
    {
      name: "ipad-air-landscape-retina",
      use: {
        ...devices["iPad (gen 7) landscape"],
        browserName: "chromium",
        viewport: { width: 1180, height: 820 },
        // Emulating DPR alone leaves Chromium's ResizeObserver device pixel
        // box at 1x. Winit needs the real 2x backing size for touch picking.
        launchOptions: { args: [...webglArgs, "--force-device-scale-factor=2"] },
        deviceScaleFactor: 2,
      },
    },

    // --- Portrait (should show rotation prompt) ---
    {
      name: "iphone-14-portrait",
      use: {
        ...devices["iPhone 14"],
        browserName: "chromium",
        // default iPhone 14 viewport is portrait (390x844)
      },
    },
  ],

  // A supplied URL selects an existing build. Never fall back to a
  // development server while testing a release or a live deployment.
  webServer: process.env.BASE_URL ? undefined : {
    command: "trunk serve --port 8080",
    cwd: "../..",
    url: BASE_URL,
    reuseExistingServer: true,
    timeout: 120_000,
    stdout: "pipe",
    stderr: "pipe",
    // Trunk's --no-color flag only accepts "true"/"false", but Playwright
    // sets NO_COLOR=1. Override to a value trunk understands.
    env: { ...process.env, NO_COLOR: "true" },
  },
});
