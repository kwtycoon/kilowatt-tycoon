// A lightweight welcome hint. Only the game checks integrity, chooses a
// generation and decides whether the queued Continue can actually run.
function hasCompanyOnDevice() {
  try {
    return ["a", "b"].some((slot) => {
      const value = localStorage.getItem("kwtycoon.company." + slot);
      return value && /^KWT5:[1-9]\d*:\d+:[A-Za-z0-9+/]{16}/.test(value);
    });
  } catch {
    // A browser that disallows storage can still play a full session.
    return false;
  }
}

// HUD-free in-game captures from the parking, host and marina playtests.
// Load one at a time. A quick start never pays for the whole collection.
function showStationTips(classic) {
  const slides = [
    ["first-street", hasCompanyOnDevice()
      ? "Continue company opens your last saved morning. If you left during a shift, you can play that shift again."
      : "One Level 2 charger is enough to open First Street. No transformer needed."],
    ["dirtworks", kwAudio.silentBrowserLaunch()
      ? "Dirtworks Depot has pull-through bays for electric quarry trucks."
      : "Every station has a second track at 2×. Tap the speaker or press F9 to mute."],
    ["marina", "At Breakwater Marina, boats charge at the docks and campers use the pull-through bays."],
    ["night", classic
      ? "Open the Nerds tab to watch a charging session unfold, from plug-in to payment."
      : "Select a charger and press Z to get a closer look. Press F8 to hide the controls."],
  ];
  const photos = document.querySelector(".launch-photos");
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  const position = document.getElementById("launch-position");
  let current = 0;
  let timer;
  let pending;

  function show(index, manual = false) {
    clearTimeout(timer);
    current = (index + slides.length) % slides.length;
    const [name, tip] = slides[current];
    const caption = document.getElementById("launch-tip");
    if (manual) caption.setAttribute("aria-live", "polite");
    caption.textContent = tip;
    position.textContent = `${current + 1} / ${slides.length}`;
    const image = pending = new Image();
    image.alt = "";
    image.dataset.scene = name;
    image.onload = () => {
      if (image !== pending) return;
      const previous = photos.lastElementChild;
      // Leave the previous photograph painted until the next one fades in.
      if (photos.childElementCount > 1) photos.firstElementChild.remove();
      photos.append(image);
      if (reduce.matches) previous?.remove();
      else image.onanimationend = () => previous?.remove();
    };
    image.src = `assets/ui/loading/${name}.webp`;
    if (!manual && !reduce.matches && !navigator.connection?.saveData) {
      timer = setTimeout(() => {
        if (!document.hidden && document.body.classList.contains("game-mode")) show(current + 1);
      }, 8500);
    }
  }
  document.getElementById("launch-prev").onclick = () => show(current - 1, true);
  document.getElementById("launch-next").onclick = () => show(current + 1, true);
  show(0);
  return () => {
    clearTimeout(timer);
    if (document.getElementById("game-launch").hidden) {
      pending = null;
      photos.replaceChildren();
    }
  };
}

// Trunk emits gzip siblings for large binaries. The plain URL also works
// with an older build, a stale CDN node or a browser without streaming gzip.
async function readGameAsset(path, consume, priority) {
  const packed = document.getElementById("game-launch").dataset.packed;
  if (packed === "gzip" && window.DecompressionStream) {
    try {
      const response = await fetch(path + ".gz", { priority });
      if (response.ok && response.body) {
        // A host may have already decoded a .gz via Content-Encoding.
        const body = response.headers.get("content-encoding") === "gzip"
          ? response.body
          : response.body.pipeThrough(new DecompressionStream("gzip"));
        return await consume(new Response(body));
      }
    } catch {
      // An interrupted or invalid compressed stream gets one plain retry.
    }
  }
  const response = await fetch(path, { priority });
  if (!response.ok) throw new Error(`Failed to load ${path} (${response.status})`);
  return consume(response);
}

// Use the same logical asset names in both modes. The ordinary tree is
// already full size when the optional web optimizer isn't installed.
const gameQuality = new URLSearchParams(location.search).get("quality");
const detailed = gameQuality === "full";
function useFullQuality() { return detailed; }
function useLowQuality() { return gameQuality === "low"; }

// Winit observes the canvas's untransformed content box in device pixels.
// Fit that box to one pixel per CSS pixel and display it at full size.
// Bevy uses the matching 1x scale for layout and pointer coordinates.
function fitLowQualityCanvas() {
  document.body.style.setProperty("--game-dpr", String(window.devicePixelRatio || 1));
}

function gameArtRoot() {
  return detailed && document.getElementById("game-launch").dataset.full || ".";
}

// Fetch near the end of the engine download. Old builds, interrupted bundles and assets
// outside the pack all fall back to Bevy's regular HTTP reader.
let startupPack, stationPack;
async function readStartupPack(url, priority = "high") {
  try {
    const bytes = await readGameAsset(url, response => response.arrayBuffer(), priority);
    const size = new DataView(bytes).getUint32(0, true);
    const index = JSON.parse(new TextDecoder().decode(new Uint8Array(bytes, 4, size)));
    const data = new Uint8Array(bytes, 4 + size);
    if (Object.values(index).some(([offset, length]) =>
      !Number.isSafeInteger(offset) || !Number.isSafeInteger(length) ||
      offset < 0 || length <= 0 || offset + length > data.length)) return;
    return { index, data };
  } catch {
    // A failed optimization must never prevent a new or resumed game.
  }
}

async function readStartupAsset(path, station, root) {
  const bytes = await packedAsset(path, station);
  if (bytes || !siteOpening) return bytes;
  // Switching locations can cancel a response after the headers arrive.
  // Finish reading the body inside the fallible JS call. Bevy's HTTP
  // reader unwraps that second promise, which can panic on frame removal.
  const response = await fetch(root + "/" + path);
  if (!response.ok) throw new Error(`Failed to load ${path} (${response.status})`);
  return new Uint8Array(await response.arrayBuffer());
}

async function packedAsset(path, station) {
  // The pack contains reduced textures. Let the full reader supply its
  // matching ground, portrait and lighting assets instead.
  if (detailed && path.startsWith("v2/")) return;
  if (station && !stationPack) {
    const url = document.getElementById("game-launch").dataset.station;
    if (url) stationPack = readStartupPack(url, "low");
  }
  const pack = await (station ? stationPack : startupPack);
  // TMX dependencies can arrive as maps/../tilesets/../world/tiles/...
  const key = path.includes("../") ? new URL(path, location.origin).pathname.slice(1) : path;
  const range = pack?.index[key];
  if (range) return pack.data.subarray(range[0], range[0] + range[1]);
}

// Let Bevy request handles at startup. None of these meshes are needed
// to pick an operator, continue a company or enter a name.
let showModels;
const menuPainted = new Promise(resolve => { showModels = resolve; });
// Keep optional work out of both the picker and save restoration. Explicit
// operator inspections can still request a figure before entering a lot.
let releaseScenery;
const stationVisible = new Promise(resolve => { releaseScenery = resolve; });
function whenStationVisible() { return stationVisible; }
// Explore needs the card photos before a station is built. Leave the
// heavier scenery and vehicles queued until play begins.
let releaseLocationPhotos;
const locationPhotos = new Promise(resolve => { releaseLocationPhotos = resolve; });
function showLocationPhotos() { releaseLocationPhotos(); }
function whenLocationPhotosNeeded() { return Promise.race([locationPhotos, stationVisible]); }
function stationLotBuilt() {
  if (!releaseScenery) return;
  const resolve = releaseScenery;
  releaseScenery = null;
  requestAnimationFrame(() => {
    performance.mark("kw-station-drawn");
    // Street and two shop rows get separate updates. Leave a clean
    // frame before committing decoded models and their GPU buffers.
    afterFrames(3, resolve);
  });
}
let retryModels;
let showClassic;
const classicArt = new Promise(resolve => { showClassic = resolve; });
function enableClassicArt() { showClassic(); stationLotBuilt(); }
function whenClassicArtNeeded() { return classicArt; }

// Schedule one decode at a time. Leave extra frames after a glTF for
// Bevy to create its materials and upload the packed vertex buffers.
function afterFrames(count, callback) {
  requestAnimationFrame(() => count > 1 ? afterFrames(count - 1, callback) : callback());
}
const decodes = [];
let decoding = false;
function nextAssetFrame(model = false) {
  return new Promise(resolve => {
    decodes.push({ resolve, model });
    if (!decoding) {
      decoding = true;
      requestAnimationFrame(releaseAsset);
    }
  });
}
function releaseAsset() {
  const job = decodes.shift();
  if (!job) {
    decoding = false;
    return;
  }
  function decode() {
    job.resolve();
    afterFrames(job.model ? 4 : 1, releaseAsset);
  }
  // Don't dispatch a glTF in front of the game's callback for this paint.
  if (window.requestIdleCallback) requestIdleCallback(decode, { timeout: 50 });
  else setTimeout(decode, 0);
}

// Called only after the game accepts the action. Leave a paint opportunity
// for the new UI and the compositor animation before linking WebGL programs.
let entering = false;
let painted = false;
function showStationEntry() {
  const status = document.getElementById("station-entry");
  if (!entering) {
    entering = true;
    status.hidden = false;
    requestAnimationFrame(() => requestAnimationFrame(() => { painted = true; }));
  }
  if (!painted) return false;
  entering = painted = false;
  // Continue can hand off directly from restoring the save to loading
  // the district. Keep a single continuous status across those two steps.
  requestAnimationFrame(() => { if (!entering) status.hidden = true; });
  return true;
}

// Give a chosen operator a clear path even on six-connection HTTP/1 hosts.
// Pause new fleet downloads while an operator is in flight. Release
// the slot before presenting a retry so other requests can still run.
const pendingModels = [];
let figures = 0;
let scenery = 0;

function admitModels() {
  while (!figures && scenery < 1 && pendingModels.length) {
    scenery++;
    pendingModels.shift()();
  }
}

async function fetchModel(path) {
  const hero = /\/operators\/(ant|doc|mallard)\.glb$/.test(path);
  if (hero) figures++;
  else await new Promise(resolve => {
    pendingModels.push(resolve);
    admitModels();
  });
  try {
    return await readGameAsset(path, async response => {
      const data = new Uint8Array(await response.arrayBuffer());
      const glb = new DataView(data.buffer);
      if (data.length < 12 || glb.getUint32(0, true) !== 0x46546c67 ||
          glb.getUint32(8, true) !== data.length) throw new Error("Invalid GLB");
      return data;
    }, hero ? "high" : "auto");
  } finally {
    if (hero) figures--;
    else scenery--;
    admitModels();
  }
}

async function loadGameModel(path) {
  await menuPainted;
  // The small service download doubles as the model availability check
  // for the launcher's in-place recovery. Decode it only after entry.
  const service = path.endsWith("/operators/service.glb");
  if (!service && !path.includes("/operators/")) await stationVisible;
  for (;;) {
    try {
      const root = gameArtRoot();
      const bytes = await fetchModel(root === "." ? path : root + "/" + path);
      if (service) await stationVisible;
      await nextAssetFrame(true);
      return bytes;
    } catch {
      // Share one in-place retry across all pending handles. Leave play,
      // local saves and already loaded models alone during an outage.
      if (!retryModels) {
        const notice = document.getElementById("model-retry");
        // This link loads the standalone game. A player can stay in the
        // running company by retrying here or switching cameras with F6.
        notice.querySelector("a").onclick = event => {
          if (window.__kwtycoon_bridge?.num_owned_sites > 0 && !window.confirm(
            "Restart in 2D? Progress since your last save will be lost. To keep playing, cancel and use Camera → Switch to 2D."
          )) event.preventDefault();
        };
        notice.hidden = false;
        retryModels = new Promise(resolve => {
          notice.querySelector("button").onclick = () => {
            notice.hidden = true;
            retryModels = null;
            resolve();
          };
        });
      }
      await retryModels;
    }
  }
}

// One-shot bridge to the setup screen. Keep names and choices in memory
// only. An unverified save hint never grants permission to start over.
let launchRequest;
function takeLaunchChoice() {
  if (!launchRequest || launchRequest.sent) return;
  launchRequest.sent = true;
  return launchRequest.choice;
}
function launchChoiceHandled(accepted) {
  launchRequest.accepted = accepted;
}

function earlySetup() {
  const form = document.getElementById("launch-choice");
  const name = document.getElementById("launch-name");
  const go = document.getElementById("launch-go");
  const resume = hasCompanyOnDevice();
  const setup = { editing: false, choice: null };
  if (resume) {
    document.getElementById("launch-resume").hidden = false;
    document.getElementById("launch-new").disabled = true;
    go.textContent = "Continue company";
  } else {
    document.getElementById("launch-new").hidden = false;
    for (const img of form.querySelectorAll("[data-portrait]")) {
      img.src = "v2/art/operators/" + img.dataset.portrait + "-portrait.jpg";
    }
    name.addEventListener("focus", () => name.select(), { once: true });
    name.oninput = () => {
      if (Array.from(name.value).length > 20) name.value = Array.from(name.value).slice(0, 20).join("");
      go.disabled = !name.value.trim();
    };
  }
  // Never replace a field that is being edited, even if the last download
  // finishes between pointerdown and click. An untouched form yields to
  // the full game menu as soon as it is ready.
  const edit = () => { setup.editing = true; };
  form.addEventListener("focusin", edit);
  form.addEventListener("pointerdown", edit);
  form.addEventListener("input", edit);
  // Winit focuses its canvas during creation. Keep a partially typed name,
  // its selection and keyboard focus on the visible form until submission.
  form.addEventListener("focusout", event => {
    if (!(event.relatedTarget instanceof HTMLCanvasElement) || form.hidden) return;
    const control = event.target;
    const { selectionStart, selectionEnd } = name;
    queueMicrotask(() => {
      if (form.hidden || form.closest("[inert]")) return;
      control.focus({ preventScroll: true });
      if (control === name) name.setSelectionRange(selectionStart, selectionEnd);
    });
  });
  form.onkeydown = event => event.stopPropagation();
  function choose(choice, message) {
    if (form.hidden) return;
    setup.choice = choice;
    setup.editing = false;
    form.hidden = true;
    const confirmation = document.getElementById("launch-confirm");
    confirmation.textContent = message;
    confirmation.hidden = false;
  }
  form.onsubmit = event => {
    event.preventDefault();
    if (resume) choose("continue", "Checking your company…");
    else if (name.value.trim()) {
      const operator = form.elements.operator.value;
      choose(operator + ":" + name.value.trim(), "Opening First Street with " + operator + "…");
    }
  };
  document.getElementById("launch-options").onclick = () => choose(null, "Opening the full menu…");
  form.hidden = false;
  requestAnimationFrame(() => performance.mark("kw-choice-ready"));
  return setup;
}

function isNetworkGame() {
  return new URLSearchParams(location.search).has("network");
}

async function launchGame(loadGame, siteOpening = false) {
  if (useLowQuality()) {
    document.body.classList.add("low-quality");
    fitLowQualityCanvas();
    window.addEventListener("resize", fitLowQualityCanvas);
  }
  const launch = document.getElementById("game-launch");
  const status = document.getElementById("launch-status");
  const percent = document.getElementById("launch-percent");
  const meter = document.getElementById("launch-meter");
  const params = new URLSearchParams(location.search);
  const network = isNetworkGame();
  const classic = !network && params.get("view") === "2d";
  launch.querySelector(".alternate-view").hidden = !classic;
  const engine = Number(launch.dataset.engineBytes);
  const retry = document.getElementById("launch-retry");
  retry.onclick = () => location.reload();
  let bytes = 0;
  let last = -1;
  let lastChange = performance.now();

  function report(message, value) {
    if (status.textContent !== message) status.textContent = message;
    if (value === last) {
      // A slow connection can still recover. Offer a restart without timing out.
      if (retry.hidden && performance.now() - lastChange > 20000 && !document.hidden) retry.hidden = false;
      return;
    }
    retry.hidden = true;
    lastChange = performance.now();
    last = value;
    meter.setAttribute("aria-valuenow", String(value));
    meter.firstElementChild.style.width = percent.textContent = value + "%";
  }

  function fail(message) {
    stopTips();
    launch.inert = false;
    document.getElementById("launch-choice").hidden = true;
    document.getElementById("launch-confirm").hidden = true;
    launch.classList.add("failed");
    status.textContent = message;
    retry.hidden = false;
  }

  launch.hidden = false;
  kwAudio.visibility();
  const stopTips = showStationTips(classic);
  let opening;
  if (siteOpening) {
    launch.querySelector(".alternate-view").hidden = true;
    report("Opening your location", 0);
    try {
      const { beginOpening } = await import("./site/opening.js");
      opening = await beginOpening(location.hash);
    } catch {
      fail("Couldn’t open this location. Check the site data and try again.");
      return;
    }
  }
  const gl = document.createElement("canvas").getContext("webgl2");
  if (!gl || !window.WebAssembly) {
    opening?.fail(null, "GRAPHICS_UNAVAILABLE");
    launch.querySelector(".alternate-view").hidden = true;
    fail("Kilowatt Tycoon needs WebAssembly and WebGL 2. Enable hardware acceleration and try again.");
    return;
  }
  gl.getExtension("WEBGL_lose_context")?.loseContext();
  // Direct practice and recording routes create their own temporary
  // company. Never offer a real save or operator on those routes.
  if (siteOpening) {
    const { details, warnings, ...seed } = opening.seed;
    window.kwSiteOpening = JSON.stringify(seed);
    showModels();
  }
  const direct = network || siteOpening || params.get("garage") === "1" ||
    params.has("dirtworks") || params.has("verify-dirtworks") || params.has("verify-dirtworks-film") ||
    params.has("frostpeak") || params.has("verify-frostpeak") || params.has("verify-frostpeak-film") ||
    params.has("verify-frostpeak-takeoff");
  const setup = classic || direct ? null : earlySetup();

  function prefetchStartup() {
    if (!classic && launch.dataset.boot) startupPack ??= readStartupPack(launch.dataset.boot);
  }
  let failure;
  function compileEngine(path) {
    return readGameAsset(path, async response => {
      let loaded = 0;
      if (!response.body || !window.TransformStream || !WebAssembly.compileStreaming) {
        const buffer = await response.arrayBuffer();
        bytes = buffer.byteLength;
        prefetchStartup();
        return WebAssembly.compile(buffer);
      }
      const stream = response.body.pipeThrough(new TransformStream({
        transform(chunk, controller) {
          loaded += chunk.byteLength;
          bytes = Math.max(bytes, loaded);
          controller.enqueue(chunk);
        },
        // Overlap the pack with compilation and engine startup. Sharing
        // bandwidth with the engine itself puts both on the critical path.
        flush: prefetchStartup,
      }));
      return WebAssembly.compileStreaming(new Response(stream, {
        headers: { "Content-Type": "application/wasm" },
      }));
    }, "high");
  }
  const onError = event => {
    const error = event.error ?? event.reason;
    if (error instanceof WebAssembly.RuntimeError) failure = error;
  };
  window.addEventListener("error", onError);
  window.addEventListener("unhandledrejection", onError);
  // A network tab can hold a live control grant only once it can poll.
  // WebGL setup and loading the station can outlast the host's idle lease.
  let readyForHost;
  if (network) {
    window.kwGameReady = new Promise(resolve => { readyForHost = resolve; });
  }
  let started = false;
  try {
    // Resolving the bindings only means the engine has started. Stay above
    // the canvas until Bevy leaves Loading and renders its first game frame.
    loadGame(compileEngine).then(() => { started = true; }, error => { failure = error; });
    let ready = false;
    const startupDeadline = performance.now() + 120_000;
    while (!failure) {
      if (opening && performance.now() > startupDeadline) throw Error("Site startup timed out");
      const state = window.__kwtycoon_bridge?.app_state;
      if (started && state && state !== "Loading") {
        if (!ready) performance.mark("kw-engine-ready");
        ready = true;
        if (!setup?.editing) break;
        report("Ready to play", 100);
        await new Promise(requestAnimationFrame);
        continue;
      }
      const portion = engine ? Math.min(bytes / engine, 1) : 0;
      const value = Math.floor(portion * 90);
      if (!started) {
        report(engine && bytes >= engine ? "Starting game engine" : "Loading game engine", value);
      } else {
        report("Preparing your station", state ? 95 : 90);
      }
      await new Promise(requestAnimationFrame);
    }
    if (failure) throw failure;
    readyForHost?.();
    // Freeze the decision before handing it to the game. Keep the loader
    // above the canvas through restore so the picker cannot flash or accept
    // a second press. A rejected request reveals the normal game menu.
    launch.inert = true;
    if (setup?.choice || siteOpening) {
      report("Preparing your station", 100);
      if (setup?.choice) launchRequest = { choice: setup.choice };
      const deadline = performance.now() + (opening ? 30_000 : 5000);
      while (!failure && launchRequest?.accepted !== false &&
             (!performance.getEntriesByName("kw-station-drawn").length || (opening && !window.kwSiteReport)) &&
             performance.now() < deadline) {
        await new Promise(requestAnimationFrame);
      }
      launchRequest = null;
      if (failure) throw failure;
      if (opening) {
        if (window.__kwtycoon_bridge?.app_state !== "Playing" ||
            !performance.getEntriesByName("kw-station-drawn").length) throw Error("Site did not start");
        opening.started(JSON.parse(window.kwSiteReport));
      }
    }
    report("Station ready", 100);
    await new Promise(requestAnimationFrame);
    document.querySelector("body.game-mode > canvas")?.focus();
    if (launch.animate && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      const fade = launch.animate({ opacity: [1, 0] }, { duration: 75, easing: "ease-out" });
      await fade.finished.catch(() => {});
    }
    launch.hidden = true;
    stopTips();
    performance.mark("kw-menu-ready");
    startupPack = undefined;
    showModels();
    if (classic) stationLotBuilt();
  } catch (error) {
    if (opening) {
      opening.fail(error);
      fail("Couldn’t start the full location. Check the layout and charger positions, then retry.");
    } else {
      console.error(error);
      fail("Couldn’t load the game. Check your connection and try again.");
    }
  } finally {
    if (siteOpening) {
      delete window.kwSiteOpening;
      delete window.kwSiteReport;
    }
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onError);
  }
}
