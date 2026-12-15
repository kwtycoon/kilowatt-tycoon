// WebKit requires a user gesture. Unlock the same context used by station
// effects and the two music channels on the first canvas interaction.
let context;
const tracks = new Map();
const effects = new Set();

export function silentBrowserLaunch() {
  return globalThis.navigator?.webdriver === true ||
    new URLSearchParams(globalThis.location?.search).get("mute") === "1";
}

function unlock(event) {
  if (!event.isTrusted || !(event.target instanceof HTMLCanvasElement)) return;
  if (globalThis.AudioContext && context?.state !== "running") {
    try {
      context ??= new AudioContext();
      context.resume().catch(() => {}); // The next interaction can try again.
    } catch {
      // Audio output may be disabled by the browser.
    }
  }
  for (const track of tracks.values()) {
    if (track.blocked && track.playing) start(track);
  }
}

if (typeof window !== "undefined" && !silentBrowserLaunch()) {
  window.addEventListener("pointerup", unlock, true);
  window.addEventListener("keydown", unlock, true);
}

function start(track) {
  track.playing = true;
  track.blocked = false;
  track.element.play().catch(error => {
    if (!track.playing) return;
    if (error.name === "NotAllowedError") track.blocked = true;
    else if (error.name !== "AbortError") console.warn("Music unavailable", error);
  });
}

export function mixMusic(path, gain) {
  let track = tracks.get(path);
  if (!track) {
    if (!gain) return;
    const element = new Audio("assets/" + path);
    element.loop = true;
    track = { element, playing: false, blocked: false };
    // Mobile Safari ignores element.volume. Use a gain node when available.
    if (context) {
      track.level = context.createGain();
      context.createMediaElementSource(element).connect(track.level).connect(context.destination);
    }
    tracks.set(path, track);
  }
  if (track.level) track.level.gain.value = gain;
  else track.element.volume = gain;
  if (gain && !track.playing) start(track);
  if (!gain && track.playing) {
    track.playing = false;
    track.element.pause();
  }
}

export function stopMusic() {
  for (const track of tracks.values()) {
    track.playing = false;
    track.element.pause();
    track.level?.disconnect();
    // src="" would fetch the page as audio in Firefox.
    track.element.removeAttribute("src");
    track.element.load();
  }
  tracks.clear();
}

export function playEffect(samples, rate) {
  if (context?.state !== "running") return;
  const source = context.createBufferSource();
  source.buffer = context.createBuffer(1, samples.length, rate);
  // The slice borrows WASM memory only for the duration of this call.
  source.buffer.copyToChannel(samples, 0);
  source.connect(context.destination);
  effects.add(source);
  source.onended = () => effects.delete(source);
  source.start();
}

export function stopEffects() {
  for (const source of effects) source.stop();
  effects.clear();
}
