// A lightweight welcome hint, even before loading the engine. The save
// plugin alone checks integrity, chooses a generation and offers Continue.
function hasCompanyOnDevice() {
  try {
    return ["a", "b"].some((slot) => {
      const value = localStorage.getItem("kwtycoon.company." + slot);
      return value && /^KWT[12]:[1-9]\d*:\d+:[A-Za-z0-9+/]{16}/.test(value);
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
    ["operators", "Choose Ant for less downtime, Mallard for more customers, or Doc for lower demand charges."],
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

// Let Bevy request handles at startup. None of these meshes are needed
// to pick an operator, continue a company or enter a name.
let showModels;
const menuPainted = new Promise(resolve => { showModels = resolve; });
function whenGameMenuReady() { return menuPainted; }
let retryModels;

// Give a chosen operator a clear path even on six-connection HTTP/1 hosts.
// An idle picker can warm the fleet. Do not start more background downloads
// while the player is waiting for a hero, or hold a slot across a retry.
const pendingModels = [];
let figures = 0;
let scenery = 0;

function admitModels() {
  while (!figures && scenery < 3 && pendingModels.length) {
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
  for (;;) {
    try {
      return await fetchModel(path);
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

async function launchGame(loadGame) {
  const launch = document.getElementById("game-launch");
  const status = document.getElementById("launch-status");
  const percent = document.getElementById("launch-percent");
  const meter = document.getElementById("launch-meter");
  const classic = new URLSearchParams(location.search).get("view") === "2d";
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
    launch.classList.add("failed");
    status.textContent = message;
    retry.hidden = false;
  }

  launch.hidden = false;
  const stopTips = showStationTips(classic);
  const gl = document.createElement("canvas").getContext("webgl2");
  if (!gl || !window.WebAssembly) {
    launch.querySelector(".alternate-view").hidden = true;
    fail("Kilowatt Tycoon needs WebAssembly and WebGL 2. Enable hardware acceleration and try again.");
    return;
  }
  gl.getExtension("WEBGL_lose_context")?.loseContext();

  let failure;
  function compileEngine(path) {
    return readGameAsset(path, async response => {
      let loaded = 0;
      if (!response.body || !window.TransformStream || !WebAssembly.compileStreaming) {
        const buffer = await response.arrayBuffer();
        bytes = buffer.byteLength;
        return WebAssembly.compile(buffer);
      }
      const stream = response.body.pipeThrough(new TransformStream({
        transform(chunk, controller) {
          loaded += chunk.byteLength;
          bytes = Math.max(bytes, loaded);
          controller.enqueue(chunk);
        },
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
  let started = false;
  try {
    // Resolving the bindings only means the engine has started. Stay above
    // the canvas until Bevy leaves Loading and renders its first game frame.
    loadGame(compileEngine).then(() => { started = true; }, error => { failure = error; });
    while (!failure) {
      const state = window.__kwtycoon_bridge?.app_state;
      if (started && state && state !== "Loading") break;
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
    report("Station ready", 100);
    await new Promise(requestAnimationFrame);
    // The game is interactive immediately, including during the dissolve.
    launch.inert = true;
    document.querySelector("body.game-mode > canvas")?.focus();
    if (launch.animate && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      const fade = launch.animate({ opacity: [1, 0] }, { duration: 220, easing: "ease-out" });
      await fade.finished.catch(() => {});
    }
    launch.hidden = true;
    stopTips();
    performance.mark("kw-menu-ready");
    showModels();
  } catch (error) {
    console.error(error);
    fail("Couldn’t load the game. Check your connection and try again.");
  } finally {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onError);
  }
}
