// Run against the root Trunk release, not the old Vite prototype.
import { chromium } from "playwright";
import { readFile, writeFile } from "node:fs/promises";

const [url = "http://127.0.0.1:8080/", output = "web"] = process.argv.slice(2);
const resume = Boolean(process.env.RESUME);
const quick = Boolean(process.env.QUICK);
const pressOffset = process.env.PRESS_AFTER_WASM_MS;
const early = Boolean(process.env.EARLY) || pressOffset !== undefined;
const browser = await chromium.launch({ channel: "chromium", args: ["--enable-gpu"] });
const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
const session = await page.context().newCDPSession(page);
const errors = [];
page.on("pageerror", e => errors.push(e.message));
page.on("console", msg => {
  if (process.env.VERBOSE && msg.type() === "error") console.error(msg.text().slice(0, 1200));
  if (/panicked at|Shader compilation failed|failed to process shader|Encountered an error in system/i.test(msg.text())) errors.push(msg.text());
});
await session.send("Network.enable");
// Keep analytics, remote fonts and other third parties out of local captures.
if (new URL(url).protocol === "http:") {
  await session.send("Network.setBlockedURLs", { urls: ["https://*"] });
}
if (process.env.MBPS) {
  await session.send("Network.emulateNetworkConditions", {
    offline: false, latency: 40, downloadThroughput: Number(process.env.MBPS) * 125000, uploadThroughput: -1,
  });
}
if (resume) {
  // Use the small, checked-in First Street save in a disposable context.
  const save = new URL("../../src/save/tests/fixtures/pre-garage.kwt", import.meta.url);
  await page.addInitScript(data => localStorage.setItem("kwtycoon.company.a", data),
    (await readFile(save, "utf8")).trim());
}
await page.addInitScript(early => {
  performance.setResourceTimingBufferSize(3000);
  const sample = window.sample = { frames: [], launcher: [], tasks: [], inputs: [], links: [], marks: {} };
  new PerformanceObserver(list => {
    for (const e of list.getEntries()) sample.tasks.push([e.startTime, e.duration]);
  }).observe({ type: "longtask", buffered: true });
  addEventListener("TrunkApplicationStarted", () => sample.marks.started = performance.now());
  let draws = 0, indices = 0;
  // Count only refreshes with actual game draws. Multiple passes or updates
  // between refreshes do not produce multiple visible frames.
  const gl = WebGL2RenderingContext.prototype;
  const link = gl.linkProgram;
  gl.linkProgram = function (program) {
    sample.links.push(performance.now());
    return link.call(this, program);
  };
  for (const name of ["drawArrays", "drawArraysInstanced", "drawElements", "drawElementsInstanced"]) {
    const draw = gl[name];
    const count = name.startsWith("drawArrays") ? 2 : 1;
    gl[name] = function (...args) {
      draws++;
      indices += args[count] * (name.endsWith("Instanced") ? args.at(-1) : 1);
      return draw.apply(this, args);
    };
  }
  addEventListener("pointerdown", e => {
    sample.inputs.push({ target: sample.target, time: e.timeStamp, dispatch: performance.now() });
  }, true);
  function collect() {
    const now = performance.now();
    const state = window.__kwtycoon_bridge;
    const input = sample.inputs.at(-1);
    if (early && !sample.marks.menu) {
      sample.launcher.push(now);
      const go = document.getElementById("launch-go");
      if (!sample.marks.choice && go?.offsetWidth && !go.disabled &&
          performance.getEntriesByName("kw-choice-ready").length) sample.marks.choice = now;
      if (sample.marks.choice && !sample.marks.portraits && document.getElementById("launch-new")?.offsetWidth &&
          [...document.querySelectorAll(".launch-cards img")].every(img => img.complete && img.naturalWidth)) {
        sample.marks.portraits = now;
      }
      sample.marks.engine ??= performance.getEntriesByName("kw-engine-ready")[0]?.startTime;
      if (input && !input.accepted) {
        input.frame ??= now;
        const changed = input.target === "Operator"
          ? document.querySelector('input[value="Ant"]:checked')
          : document.getElementById("launch-confirm")?.offsetWidth;
        if (changed) input.accepted = now;
      }
    }
    if (draws) {
      sample.frames.push([now, draws, indices]);
      if (input && !input.frame) input.frame = now;
      if (input && !input.accepted && state && (!early || sample.marks.menu)) {
        const opening = document.getElementById("station-entry")?.hidden === false;
        const changed = {
          NextButton: state.elements.StartButton?.width,
          StartButton: opening || (state.elements.TutorialSkipButton?.width && state.perspective),
          "Button_Continue company": opening || (state.perspective && !state.elements["Button_Continue company"]),
          TutorialSkipButton: !state.tutorial_step,
          pad: state.cash < sample.cash,
        };
        if (changed[input.target]) input.accepted = now;
      }
      // Wait for the foreground batch and working controls. During Continue
      // the save chooser can disappear several frames before the 3D lot.
      if (!sample.marks.station && state?.perspective && (!early || sample.marks.menu) &&
          performance.getEntriesByName("kw-station-drawn").length && (
        (input?.target === "StartButton" && state.elements.TutorialSkipButton?.width) ||
        (input?.target === "Button_Continue company" && !state.elements["Button_Continue company"] &&
          state.cash === 997000 && state.elements.StartDayButton?.width)
      )) {
        sample.marks.station ??= now;
      }
      draws = indices = 0;
    }
    if (!sample.marks.menu && performance.getEntriesByName("kw-menu-ready").length &&
        (early || state?.elements.NextButton?.width || state?.elements["Button_Continue company"]?.width)) {
      sample.marks.ready = performance.getEntriesByName("kw-menu-ready")[0].startTime;
      sample.marks.menu = now;
    }
    requestAnimationFrame(collect);
  }
  requestAnimationFrame(collect);
}, early);

async function clickLauncher(name, selector, trigger) {
  await page.evaluate(name => window.sample.target = name, name);
  if (trigger) {
    // Resolve the target before the engine gets busy. A locator click
    // waits for stable frames and misses exactly the stall we're probing.
    const { x, y, width, height } = await page.locator(selector).boundingBox();
    await page.mouse.move(x + width / 2, y + height / 2);
    await trigger;
    await page.mouse.down();
    await page.mouse.up();
  } else {
    await page.locator(selector).click();
  }
  await page.waitForFunction(name => {
    const input = window.sample.inputs.at(-1);
    return input?.target === name && input.accepted;
  }, name);
}

async function click(name) {
  const [x, y] = await page.evaluate(name => {
    const state = window.__kwtycoon_bridge;
    window.sample.target = name;
    window.sample.cash = state.cash;
    const targets = Object.entries(state.elements).filter(([k]) =>
      name === "pad" ? k.startsWith("PlacementHint_Charger_") : k === name);
    const distance = ([, r]) => Math.hypot(r.x - innerWidth / 2, r.y - innerHeight / 2);
    const [, rect] = targets.sort((a,b) => distance(a) - distance(b))[0];
    return [rect.x + rect.width / 2, rect.y + rect.height / 2];
  }, name);
  await page.mouse.move(x, y);
  if (process.env.TAP) await page.mouse.click(x, y);
  else await page.mouse.down();
  try {
    await page.waitForFunction(name => {
      const input = window.sample.inputs.at(-1);
      return input?.target === name && input.accepted;
    }, name, { timeout: 15000 });
  } finally {
    if (!process.env.TAP) await page.mouse.up();
  }
}
try {
  if (process.env.CPU) {
    await session.send("Profiler.enable");
    await session.send("Profiler.start");
  }
  const game = new URL(url);
  game.searchParams.set("mute", "1");
  game.hash = "play";
  const trigger = pressOffset === undefined ? null : page.waitForResponse(/\.wasm(?:\.gz)?$/)
    .then(response => response.finished())
    .then(() => new Promise(resolve => setTimeout(resolve, Number(pressOffset))));
  await page.goto(game.href, { waitUntil: "domcontentloaded" });
  if (early) {
    await page.waitForFunction(() => window.sample.marks.choice);
    if (!quick) await page.waitForTimeout(350);
    if (!resume) {
      await clickLauncher("Operator", '.launch-cards label:has(input[value="Ant"])');
      await page.locator("#launch-name").fill("Early Bird");
      if (!quick) await page.waitForTimeout(600);
    }
    await clickLauncher(resume ? "Button_Continue company" : "StartButton", "#launch-go", trigger);
    await page.waitForFunction(() => window.sample.marks.station, null, { timeout: 90000 });
  } else {
    await page.waitForFunction(() => window.sample.marks.menu, null, { timeout: 90000 });
    if (!quick) await page.waitForTimeout(350);
  }
  if (resume) {
    if (!early) await click("Button_Continue company");
    await page.waitForFunction(() => window.sample.marks.station && window.__kwtycoon_bridge.cash === 997000);
    // Exercise the restored lot as soon as it appears without mutating it.
    await page.keyboard.press("Digit1");
    await page.waitForFunction(() => window.__kwtycoon_bridge.selected_build_tool === "ChargerL2" &&
      Object.keys(window.__kwtycoon_bridge.elements).some(k => k.startsWith("PlacementHint_Charger_")));
    await page.keyboard.press("Escape");
    await page.waitForTimeout(3000);
  } else {
    if (!early) {
      await click("NextButton");
      if (!quick) await page.waitForTimeout(600);
      await click("StartButton");
    }
    await page.waitForFunction(() => window.sample.marks.station);
    if (!quick) await page.waitForTimeout(400);
    await click("TutorialSkipButton");
    if (!quick) await page.waitForTimeout(2400);
    await page.keyboard.press("Digit1");
    await page.waitForFunction(() => window.__kwtycoon_bridge.selected_build_tool === "ChargerL2");
    await page.waitForFunction(() => Object.keys(window.__kwtycoon_bridge.elements).some(k => k.startsWith("PlacementHint_Charger_")));
    if (!quick) await page.waitForTimeout(500);
    await click("pad");
    if (!await page.evaluate(() => window.sample.cash - window.__kwtycoon_bridge.cash === 3000)) {
      throw Error("Expected one Level 2 purchase");
    }
    await page.keyboard.press("Escape");
    await page.waitForTimeout(quick ? 4000 : 900);
  }
  if (process.env.SCREEN) await page.screenshot({ path: output + ".png" });
  await page.keyboard.down("KeyA");
  await page.evaluate(() => window.sample.marks.pan = performance.now());
  await page.waitForTimeout(3000);
  await page.keyboard.up("KeyA");
  await page.evaluate(() => window.sample.marks.end = performance.now());
} catch (error) {
  await page.screenshot({ path: output + "-error.png" });
  console.error(errors, await page.evaluate(() => [document.querySelector("#launch-status")?.textContent,
    Object.keys(window.__kwtycoon_bridge?.elements ?? {}), window.__kwtycoon_bridge?.selected_build_tool]));
  throw error;
} finally {
  if (process.env.CPU) {
    const { profile } = await session.send("Profiler.stop");
    // Only use a symbol map produced from the exact same optimized module.
    if (process.env.SYMBOLS) {
      const symbols = (await readFile(process.env.SYMBOLS, "utf8")).split("\n");
      for (const { callFrame } of profile.nodes) {
        const match = /^wasm-function\[(\d+)\]$/.exec(callFrame.functionName);
        if (!match) continue;
        const line = symbols[Number(match[1])];
        if (!line?.startsWith(match[1] + ":")) continue;
        const name = line.slice(match[1].length + 1)
          .replace(/\\5b[0-9a-f]{16}\\5d/g, "")
          .replace(/\\([0-9A-Fa-f]{2})/g, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
        callFrame.functionName = name + " [" + match[1] + "]";
      }
    }
    await writeFile(output + ".cpuprofile", JSON.stringify(profile));
  }
  const result = await page.evaluate(() => {
    const gl = document.querySelector("canvas")?.getContext("webgl2");
    const debug = gl?.getExtension("WEBGL_debug_renderer_info");
    const gpu = debug ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL) : gl?.getParameter(gl.RENDERER);
    const resources = performance.getEntriesByType("resource").filter(r => r.name.startsWith(location.origin))
      .map(r => [r.name.slice(location.origin.length), r.startTime, r.responseEnd, r.encodedBodySize]);
    const startup = performance.getEntriesByType("mark")
      .filter(mark => mark.name.startsWith("kw-start-"))
      .map(mark => [mark.name.slice("kw-start-".length), mark.startTime]);
    return { ...window.sample, startup, resources, gpu };
  });
  await browser.close();
  result.browser = browser.version();
  result.mbps = Number(process.env.MBPS) || null;
  result.click = process.env.TAP ? "tap" : "hold";
  result.errors = errors;
  result.quick = quick;
  result.early = early;
  if (pressOffset !== undefined) result.pressAfterWasmMs = Number(pressOffset);
  await writeFile(output + ".json", JSON.stringify(result));
  const { marks, inputs, frames, resources, tasks } = result;
  const round = n => Math.round(n * 10) / 10;
  console.log(result.browser, result.gpu, marks, errors);
  const bytes = list => round(list.reduce((sum, r) => sum + r[3], 0) / 1e6);
  if (result.startup.length) {
    const stages = [...result.startup, ["ready", marks.engine ?? marks.ready]];
    console.log("Startup stages including yields (ms)", Object.fromEntries(
      result.startup.map(([name, start], i) => [name, round(stages[i + 1][1] - start)])));
  }
  const firstChoice = early ? marks.choice : marks.ready;
  console.log("MB started before choice / total", bytes(resources.filter(r => r[1] < firstChoice)), bytes(resources));
  console.table(inputs.map(i => ({ target: i.target, time: round(i.time), dispatch: round(i.dispatch - i.time),
    nextDraw: round(i.frame - i.time), changed: round(i.accepted - i.time) })));
  const action = inputs[resume ? 0 : 1]?.time;
  const entry = early ? Math.max(action, marks.engine) : action;
  const choice = early ? marks.choice : marks.menu;
  console.log("Start/Continue to 3D (ms)", round(marks.station - action));
  if (early) {
    const gaps = result.launcher.slice(1).map((t, i) => t - result.launcher[i]);
    console.log("Early choice / engine ready / handoff / playable from navigation (ms)",
      ...[choice, marks.engine, marks.station - entry, marks.station].map(round));
    console.log("Max launcher refresh gap (ms)", round(Math.max(...gaps)));
  }
  const links = (from, to) => result.links.filter(t => from <= t && t < to).length;
  console.log("Program links before entry / entry to lot / after lot",
    links(0, entry), links(entry, marks.station), links(marks.station, marks.end));
  const downloadEnd = resources.find(([url]) => /\.wasm(?:\.gz)?$/.test(url))?.[2];
  if (pressOffset !== undefined) console.log("Actual press after download (ms)", round(action - downloadEnd));
  let failed = !(choice < 5000 && marks.station >= entry && marks.station - entry <= 500) ||
    (early && (pressOffset === undefined
      ? !(action < downloadEnd && action < marks.started)
      : !(downloadEnd <= action && action < marks.engine))) ||
    inputs.length !== (resume ? 1 : 4) || inputs.some(i => !(i.accepted - i.time <= 100));
  for (const [label, from, to] of [["setup", choice, action], ["enter", entry, marks.pan], ["pan", marks.pan, marks.end]]) {
    // The launcher is HTML. Only count drawn WebGL frames for gameplay.
    const times = early && label === "setup" ? result.launcher : frames.map(([t]) => t);
    // The callback that reports engine readiness can end a long startup
    // task. Keep its entire gap in the launcher trace. Start the handoff
    // clock at readiness, including any delay until the next WebGL draw.
    const values = times.slice(1).flatMap((t, i) => {
      const previous = early && label === "enter" ? Math.max(from, times[i]) : times[i];
      return from <= t && t < to && t > previous ? [t - previous] : [];
    }).sort((a,b) => a-b);
    // An immediate click can leave no interval wholly inside setup. Its
    // straddling frame is still included in the entry window.
    if (quick && label === "setup" && !values.length) continue;
    if (!values.length) {
      failed = true;
      continue;
    }
    const fps = values.length * 1000 / values.reduce((a,b) => a+b);
    const p95 = values[Math.ceil(values.length * 0.95)-1];
    if (fps < 30 || p95 > 33.34 || values.at(-1) > 100) failed = true;
    console.log(label, { fps: round(fps),
      p95: round(p95), max: round(values.at(-1)),
      over100: values.filter(d => d > 100).length, tasks: tasks.filter(([t]) => from <= t && t < to).length });
  }
  console.log(early ? "Early choice and post-engine budget" : "Performance budget", failed ? "MISSED" : "MET");
  if (errors.length || (process.env.STRICT && failed)) process.exitCode = 1;
}
