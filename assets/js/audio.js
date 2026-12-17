// The loader and Bevy share one music transport. Don't block startup on a
// download or open an output device on a forced-silent launch.
window.kwAudio = (() => {
  const silent = navigator.webdriver === true || new URLSearchParams(location.search).get("mute") === "1";
  const key = "kwtycoon.audio.v1";
  const loader = "sounds/score/ignition.ogg";
  const overlay = document.getElementById("game-launch");
  const button = document.getElementById("launch-audio");
  const tracks = new Map();
  const effects = new Set();
  let context;
  let attached = false;
  let pending = -1;
  let enabled = false;
  let music = "full";
  try {
    const pref = JSON.parse(localStorage.getItem(key));
    if (typeof pref?.enabled === "boolean" && ["full", "soft", "off"].includes(pref.music)) {
      enabled = pref.enabled;
      music = pref.music;
    }
  } catch { /* A private tab can still change sound for this run. */ }

  const loading = () => !overlay.hidden;
  const inGame = () => !document.hidden && document.body.classList.contains("game-mode");

  function unlock() {
    if (silent || !inGame()) return;
    try {
      context ??= new AudioContext();
      if (context.state !== "running") context.resume().catch(() => {});
      if (!attached && loading()) playLoader();
    } catch { /* No output device. The game must still start. */ }
  }

  function visibility() {
    if (!inGame()) {
      context?.suspend().catch(() => {});
    } else if (context || navigator.userActivation?.isActive && enabled) {
      unlock();
    }
  }

  // Some decoders expose the padded last Vorbis block. The final Ogg
  // page gives the precise PCM frame count before browser resampling.
  function duration(bytes) {
    const view = new DataView(bytes);
    const first = 27 + view.getUint8(26);
    const rate = view.getUint32(first + 12, true);
    // A page holds at most 255 segments of 255 bytes plus its header.
    for (let i = bytes.byteLength - 27; i >= Math.max(0, bytes.byteLength - 65307); --i) {
      if (view.getUint32(i) === 0x4f676753 && (view.getUint8(i + 5) & 4)) {
        return Number(view.getBigUint64(i + 6, true)) / rate;
      }
    }
    return Infinity;
  }

  // Decoders can trim the opening Vorbis block differently. Match the
  // slope across a discontinuity over 3 ms on each side of the seam.
  // This keeps the beat length exact and leaves smooth joins alone.
  function smoothJoin(buffer, seconds) {
    const end = Math.min(buffer.length, Math.round(seconds * buffer.sampleRate));
    const span = Math.min(Math.floor(end / 2), Math.round(buffer.sampleRate * 0.003));
    if (span < 2) return;
    for (let channel = 0; channel < buffer.numberOfChannels; ++channel) {
      const samples = buffer.getChannelData(channel);
      const before = samples[end - 1] - samples[end - 2];
      const after = samples[1] - samples[0];
      const step = samples[0] - samples[end - 1];
      if (Math.abs(step) <= Math.max(Math.abs(before), Math.abs(after))) continue;
      const jump = step - (before + after) / 2;
      for (let i = 0; i < span; ++i) {
        const correction = jump * 0.25 * (1 + Math.cos(Math.PI * i / span));
        samples[i] -= correction;
        samples[end - 1 - i] += correction;
      }
    }
  }

  // A decoded buffer loops on the sample clock, even if a render frame stalls.
  // Rust holds the outgoing track until this one has decoded.
  function prepare(path) {
    if (silent || !context || !inGame()) return false;
    const track = tracks.get(path);
    if (track && !track.retry) return !!track.buffer || track.failed;
    const next = track ?? { request: new AbortController(), offset: 0, gain: 0 };
    next.retry = next.failed = false;
    tracks.set(path, next);
    fetch("assets/" + path, {
      signal: next.request.signal, priority: "low", cache: track ? "reload" : "default",
    })
      .then(response => {
        if (!response.ok) throw new Error(String(response.status));
        return response.arrayBuffer();
      })
      .then(bytes => {
        next.seconds = duration(bytes);
        return context.decodeAudioData(bytes);
      })
      .then(buffer => {
        if (tracks.get(path) !== next) return;
        next.seconds = Math.min(next.seconds, buffer.duration);
        smoothJoin(buffer, next.seconds);
        next.buffer = buffer;
        if (!attached && path === loader) playLoader();
        else if (next.wanted) mixMusic(path, next.wanted);
      })
      .catch(error => {
        if (tracks.get(path) !== next) return;
        // Retry a dropped request once. Only the active screen calls
        // prepare, so muting or changing stations cancels the retry.
        if (!track) {
          window.setTimeout(() => {
            if (tracks.get(path) === next) allowRetry(next);
          }, 750);
          return;
        }
        next.failed = true;
        console.warn("Music unavailable", path, error);
      });
    return false;
  }

  function allowRetry(track) {
    track.retry = true;
    if (!attached && loading()) playLoader();
  }

  function mixMusic(path, gain) {
    const track = tracks.get(path);
    if (!track) return;
    // A failed channel can recover after the mixer has reached its
    // target. Apply the latest level when its buffer finally arrives.
    if (!track.buffer) {
      track.wanted = gain;
      if (!gain && track.failed) track.retry = true;
      return;
    }
    if (track.gain === gain) return;
    const now = context.currentTime;
    track.gain = gain;
    if (!gain) {
      if (!track.source) return;
      track.offset = (track.offset + now - track.started) % track.seconds;
      const level = track.level.gain;
      level.cancelScheduledValues(now);
      level.setTargetAtTime(0, now, 0.003);
      track.source.stop(now + 0.018);
      track.source = null;
      return;
    }
    if (!track.source) {
      const source = context.createBufferSource();
      const level = context.createGain();
      level.gain.value = 0;
      source.buffer = track.buffer;
      source.loop = true;
      source.loopEnd = track.seconds;
      source.connect(level).connect(context.destination);
      source.onended = () => { source.disconnect(); level.disconnect(); };
      source.start(now, track.offset);
      track.started = now;
      track.level = level;
      track.source = source;
    }
    track.level.gain.setTargetAtTime(gain, now, attached ? 0.025 : 0.11);
  }

  function release(path) {
    const track = tracks.get(path);
    if (!track) return;
    mixMusic(path, 0);
    tracks.delete(path);
    track.request.abort();
  }

  function playLoader() {
    if (!enabled || music === "off") {
      if (tracks.get(loader)?.buffer) mixMusic(loader, 0);
      else release(loader);
    } else if (prepare(loader)) {
      mixMusic(loader, music === "soft" ? 0.4 : 1);
    }
  }

  function display() {
    button.setAttribute("aria-pressed", String(enabled));
    button.querySelector("span").textContent = enabled ? "Sound on" : "Sound off";
    button.title = enabled ? "Mute sound (F9)" : "Turn on sound (F9)";
  }

  function toggle() {
    if (silent || !loading()) return;
    enabled = !enabled;
    pending = Number(enabled);
    try { localStorage.setItem(key, JSON.stringify({ enabled, music })); } catch {}
    display();
    if (enabled) unlock();
    if (!attached && !enabled) playLoader();
  }

  function playEffect(samples, rate) {
    if (context?.state !== "running" || !inGame()) return;
    const source = context.createBufferSource();
    source.buffer = context.createBuffer(1, samples.length, rate);
    // The slice borrows WASM memory only for the duration of this call.
    source.buffer.copyToChannel(samples, 0);
    source.connect(context.destination);
    effects.add(source);
    source.onended = () => effects.delete(source);
    source.start();
  }

  function stopEffects() {
    for (const source of effects) source.stop();
    effects.clear();
  }

  if (!silent) {
    button.hidden = false;
    display();
    button.addEventListener("click", toggle);
    // A canvas button may be handled by Bevy on the next frame, after
    // WebKit has cleared its gesture permission. Unlock in the event itself.
    const gesture = event => {
      if (!event.isTrusted || !inGame()) return;
      if (event.code === "F9" && loading()) {
        event.preventDefault();
        event.stopImmediatePropagation();
        if (!event.repeat) toggle();
      } else if (event.target instanceof HTMLCanvasElement || loading() && enabled) {
        unlock();
      }
    };
    window.addEventListener("pointerup", gesture, true);
    window.addEventListener("keydown", gesture, true);
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("online", () => {
      for (const track of tracks.values()) if (track.failed) allowRetry(track);
    });
    window.addEventListener("pagehide", () => context?.suspend().catch(() => {}));
    window.addEventListener("pageshow", visibility);
  }

  return {
    silentBrowserLaunch: () => silent,
    visibility, loading, prepare, mixMusic, release, playEffect, stopEffects,
    claimLoader() {
      attached = true;
      // Include an in-flight request so the first game mix also owns cleanup.
      return tracks.get(loader)?.gain ?? -1;
    },
    takeLoaderSound() {
      const value = pending;
      pending = -1;
      return value;
    },
  };
})();
