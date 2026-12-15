// A lightweight welcome hint, even before loading the engine. The save
// plugin alone checks integrity, chooses a generation and offers Continue.
function hasCompanyOnDevice() {
  try {
    return ["a", "b"].some((slot) => {
      const value = localStorage.getItem("kwtycoon.company." + slot);
      return value && /^KWT1:[1-9]\d*:\d+:[A-Za-z0-9+/]{16}/.test(value);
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

// Trunk fetches the engine and Bevy fetches the models. Count the decoded
// bytes as they pass through, without a second request, clone or full buffer.
function trackDownloads(onBytes, onFailure) {
  const original = window.fetch;
  const base = new URL(".", document.baseURI).href;
  async function measuredFetch(input, options) {
    const url = new URL(input instanceof Request ? input.url : input, document.baseURI);
    const request = original.call(window, input, options);
    if (!url.href.startsWith(base) || !/\.(wasm|glb)$/.test(url.pathname)) return request;
    const response = await request.catch(error => {
      onFailure(error);
      throw error;
    });
    if (!response.ok) onFailure(new Error(`Failed to load ${url.pathname} (${response.status})`));
    if (!response.ok || !response.body || !window.TransformStream) return response;
    const stream = response.body.pipeThrough(new TransformStream({
      transform(chunk, controller) {
        onBytes(chunk.byteLength);
        controller.enqueue(chunk);
      },
    }));
    return new Response(stream, response);
  }
  window.fetch = measuredFetch;
  return () => {
    if (window.fetch === measuredFetch) window.fetch = original;
  };
}

async function launchGame(loadGame) {
  const launch = document.getElementById("game-launch");
  const status = document.getElementById("launch-status");
  const percent = document.getElementById("launch-percent");
  const meter = document.getElementById("launch-meter");
  const classic = new URLSearchParams(location.search).get("view") === "2d";
  const engine = Number(launch.dataset.engineBytes);
  const total = engine + (classic ? 0 : Number(launch.dataset.modelBytes));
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
  const restoreFetch = trackDownloads(count => { bytes += count; }, error => { failure = error; });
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
    loadGame().then(() => { started = true; }, error => { failure = error; });
    while (!failure) {
      const state = window.__kwtycoon_bridge?.app_state;
      if (started && state && state !== "Loading") break;
      // Reserve the last tenth for scene assembly and GPU preparation.
      const portion = total ? Math.min(bytes / total, 1) : 0;
      const value = Math.floor(portion * 90);
      if (!started) {
        report(engine && bytes >= engine ? "Starting game engine" : "Loading game engine", value);
      } else if (classic || portion === 1) {
        report("Preparing your station", state ? 95 : 90);
      } else {
        report("Loading 3D models", value);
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
  } catch (error) {
    console.error(error);
    fail("Couldn’t load the game. Check your connection and try again.");
  } finally {
    window.removeEventListener("error", onError);
    window.removeEventListener("unhandledrejection", onError);
    restoreFetch();
  }
}
