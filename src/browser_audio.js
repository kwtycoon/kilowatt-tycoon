// WebKit requires a user gesture for audio. Reuse the context unlocked by a
// canvas interaction when an effect occurs later, outside the input handler.
let context;
let activeMusic;
let blockedMusic;
const effects = new Map();

export function silentBrowserLaunch() {
  return globalThis.navigator?.webdriver === true ||
    new URLSearchParams(globalThis.location?.search).get("mute") === "1";
}

function unlock(event) {
  if (!event.isTrusted || !(event.target instanceof HTMLCanvasElement)) return;
  if (blockedMusic?.src) playMusic(blockedMusic);
  if (!globalThis.AudioContext || context?.state === "running") return;
  try {
    context ??= new AudioContext();
    context.resume().catch(() => {}); // The next interaction can try again.
  } catch {
    // Audio output may be disabled by the browser.
  }
}

if (typeof window !== "undefined" && !silentBrowserLaunch()) {
  window.addEventListener("pointerup", unlock, true);
  window.addEventListener("keydown", unlock, true);
}

export function playMusic(element) {
  activeMusic = element;
  blockedMusic = undefined;
  element.play().catch(error => {
    if (activeMusic !== element) return;
    if (error.name === "NotAllowedError") blockedMusic = element;
    else if (error.name !== "AbortError") console.warn("Music unavailable", error);
  });
}

export function pauseMusic(element) {
  if (activeMusic === element) activeMusic = undefined;
  if (blockedMusic === element) blockedMusic = undefined;
  element.pause();
}

export async function playEffect(path) {
  if (context?.state !== "running") return;
  try {
    if (!effects.has(path)) {
      effects.set(path, fetch(path).then(response => {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.arrayBuffer();
      }).then(bytes => context.decodeAudioData(bytes)));
    }
    const buffer = await effects.get(path);
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(context.destination);
    source.start();
  } catch (error) {
    effects.delete(path);
    console.warn("Sound effect unavailable", error);
  }
}
