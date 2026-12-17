// node --test tools/audio/browser.test.mjs
// Exercise the shipped controller in isolation. No browser, device or network.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { setImmediate as tick } from "node:timers/promises";

const player = readFileSync(new URL("../../assets/js/audio.js", import.meta.url), "utf8");
const opening = readFileSync(new URL("../../assets/sounds/score/ignition.ogg", import.meta.url));
const theme = "sounds/score/ignition.ogg";

function loader({ forced = false, automated = false, saved = null, hold = false } = {}) {
  const starts = [], requests = [], events = {};
  const label = {};
  const button = {
    hidden: true, querySelector: () => label, setAttribute() {},
    addEventListener: (event, callback) => { events[event] = callback; },
  };
  const overlay = { hidden: false };
  const addEventListener = button.addEventListener;
  const document = {
    addEventListener, body: { classList: { contains: () => true } },
    getElementById: id => id === "launch-audio" ? button : overlay,
  };
  const window = { addEventListener };
  let context, finish;
  const pending = new Promise(resolve => { finish = resolve; });
  const storage = {
    getItem: () => saved,
    setItem: (_, value) => { saved = value; },
  };
  class FakeContext {
    constructor() { context = this; }
    currentTime = 0;
    state = "running";
    async suspend() { this.state = "suspended"; }
    async resume() { this.state = "running"; }
    // Simulate a decoder exposing extra samples after the final granule.
    async decodeAudioData() { return { duration: 38.418854 }; }
    createGain() {
      return { connect() {}, disconnect() {}, gain: {
        cancelScheduledValues() {}, setTargetAtTime(n) { this.value = n; },
      }};
    }
    createBufferSource() {
      return {
        connect(gain) { this.level = gain.gain; return gain; },
        disconnect() {},
        start(_, offset) { this.offset = offset; starts.push(this); },
        stop() { this.stopped = true; this.onended?.(); },
      };
    }
  }
  runInNewContext(player, {
    window, document, navigator: { webdriver: automated }, AudioContext: FakeContext,
    location: { search: forced ? "?mute=1" : "" }, localStorage: storage,
    URLSearchParams, AbortController, console,
    fetch: async (url, options) => {
      requests.push({ url, signal: options.signal });
      if (hold) await pending;
      return { ok: true, arrayBuffer: () => Uint8Array.from(opening).buffer };
    },
  });
  return { audio: window.kwAudio, requests, starts, events, button, document, finish,
    context: () => context, prefs: () => JSON.parse(saved) };
}

test("explicit mute and automation cannot be undone by a saved preference", () => {
  for (const config of [{ forced: true }, { automated: true }]) {
    const x = loader({ ...config, saved: '{"enabled":true,"music":"full"}' });
    assert(x.audio.silentBrowserLaunch());
    assert(x.button.hidden);
    assert(!x.audio.prepare(theme));
    assert.equal(x.context(), undefined);
    assert.equal(x.requests.length, 0);
  }
});

test("one opening, no padded beat, hold and resume across the canvas handoff", async () => {
  const x = loader();
  assert.equal(x.requests.length, 0);
  x.events.click();
  await tick();
  assert.deepEqual(x.prefs(), { enabled: true, music: "full" });
  assert.equal(x.audio.takeLoaderSound(), 1);
  assert.equal(x.audio.takeLoaderSound(), -1);
  assert.equal(x.audio.claimLoader(), 1);
  assert.equal(x.starts.length, 1);
  assert.equal(x.starts[0].loopEnd, 38.4);
  x.context().currentTime = 40.4;
  x.audio.mixMusic(theme, 0);
  assert(x.starts[0].stopped);
  x.audio.mixMusic(theme, 0.4);
  assert.equal(x.requests.length, 1);
  assert.equal(x.starts[1].offset, 2);
  assert.equal(x.starts[1].level.value, 0.4);
  x.document.hidden = true;
  x.events.visibilitychange();
  assert.equal(x.context().state, "suspended");
  x.document.hidden = false;
  x.events.visibilitychange();
  assert.equal(x.context().state, "running");
  x.audio.release(theme);
  assert(x.starts[1].stopped);
});

test("loading screen mute holds a decoded cue without fetching it twice", async () => {
  const x = loader();
  x.events.click();
  await tick();
  x.context().currentTime = 3.5;
  x.events.click();
  x.events.click();
  await tick();
  assert.equal(x.requests.length, 1);
  assert.equal(x.starts[1].offset, 3.5);
});

test("a cancelled load can finish late without starting sound", async () => {
  const x = loader({ hold: true });
  x.events.click();
  x.events.click();
  assert.equal(x.prefs().enabled, false);
  assert(x.requests[0].signal.aborted);
  x.finish();
  await tick();
  assert.equal(x.starts.length, 0);
  assert.equal(x.audio.claimLoader(), -1);
});

test("a music-only mute survives switching master off and on", async () => {
  const x = loader({ saved: '{"enabled":true,"music":"off"}' });
  x.events.click();
  x.events.click();
  await tick();
  assert.equal(x.requests.length, 0);
  assert.equal(x.prefs().music, "off");
});
