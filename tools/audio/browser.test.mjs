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

function loader({ forced = false, automated = false, saved = null, hold = false, drops = 0 } = {}) {
  const starts = [], requests = [], events = {}, timers = [], warnings = [];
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
  const window = { addEventListener, setTimeout: callback => timers.push(callback) };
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
    async decodeAudioData() {
      const sampleRate = 8_000;
      const length = 38.4 * sampleRate + 150;
      const channels = [new Float32Array(length), new Float32Array(length)];
      return {
        sampleRate, length, duration: length / sampleRate,
        numberOfChannels: 2, getChannelData: i => channels[i],
      };
    }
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
    URLSearchParams, AbortController, console: { warn: (...args) => warnings.push(args) },
    fetch: async (url, options) => {
      requests.push({ url, signal: options.signal, cache: options.cache });
      if (requests.length <= drops) throw new Error("Connection dropped");
      if (hold) await pending;
      return { ok: true, arrayBuffer: () => Uint8Array.from(opening).buffer };
    },
  });
  return { audio: window.kwAudio, requests, starts, events, button, document, finish, timers, warnings,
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

test("F9 consumes one trusted press during loading and hands the same setting to the game", () => {
  const x = loader();
  let stopped = 0;
  const press = { code: "F9", isTrusted: true, preventDefault() {}, stopImmediatePropagation() { stopped++; } };
  x.events.keydown({ ...press, isTrusted: false });
  assert.equal(x.audio.takeLoaderSound(), -1);
  x.events.keydown(press);
  x.events.keydown({ ...press, repeat: true });
  assert.equal(stopped, 2);
  assert.deepEqual(x.prefs(), { enabled: true, music: "full" });
  assert.equal(x.audio.takeLoaderSound(), 1);
  assert.equal(x.audio.takeLoaderSound(), -1);
  x.events.click();
  assert.equal(x.audio.takeLoaderSound(), 0);
  assert.equal(x.prefs().enabled, false);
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

test("a decoder skip is repaired at the loop point without changing timing or smooth channels", async () => {
  const x = loader();
  x.audio.claimLoader();
  x.events.click();
  const ctx = x.context();
  const buffer = await ctx.decodeAudioData();
  const end = 38.4 * buffer.sampleRate;
  const left = buffer.getChannelData(0);
  left.fill(0.125, 0, end / 2);
  left.fill(-0.125, end / 2, end);
  left.fill(0.75, end);
  const right = buffer.getChannelData(1);
  right.set([0, 0.125]);
  right.set([-0.25, -0.125], end - 2);
  const smooth = right.slice();
  ctx.decodeAudioData = async () => buffer;
  x.audio.prepare(theme);
  await tick();
  x.audio.mixMusic(theme, 1);
  assert.equal(x.starts[0].loopEnd, 38.4);
  assert.equal(left[0], left[end - 1]);
  const span = buffer.sampleRate * 0.003;
  assert.equal(left[span], 0.125);
  assert.equal(left[end - 1 - span], -0.125);
  assert.equal(left[end], 0.75);
  assert.deepEqual(right, smooth);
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

test("a dropped opening retries once unless muted or handed off", async () => {
  for (const action of ["stay", "mute", "handoff"]) {
    const x = loader({ drops: 1 });
    x.events.click();
    await tick();
    assert.equal(x.timers.length, 1);
    if (action === "mute") x.events.click();
    if (action === "handoff") {
      x.audio.claimLoader();
      x.audio.release(theme);
    }
    x.timers.shift()();
    await tick();
    assert.equal(x.requests.length, action === "stay" ? 2 : 1);
    assert.equal(x.starts.length, action === "stay" ? 1 : 0);
    if (action === "stay") assert.equal(x.requests[1].cache, "reload");
    assert.equal(x.warnings.length, 0);
  }
});

test("a station outage cannot cause a fetch loop and recovers at the current level", async () => {
  for (const trigger of ["online", "unmute"]) {
    const x = loader({ drops: 2 });
    const path = "sounds/score/express.ogg";
    x.audio.claimLoader();
    x.events.click();
    assert.equal(x.audio.prepare(path), false);
    await tick();
    x.timers.shift()();
    assert.equal(x.requests.length, 1);
    assert.equal(x.audio.prepare(path), false);
    await tick();
    // Finish fading the outgoing cue after two failed attempts.
    for (let i = 0; i < 120; i++) assert.equal(x.audio.prepare(path), true);
    x.audio.mixMusic(path, 1);
    x.audio.mixMusic(path, 0.4);
    assert.equal(x.requests.length, 2);
    assert.equal(x.warnings.length, 1);
    assert.equal(x.starts.length, 0);
    if (trigger === "online") x.events.online();
    else x.audio.mixMusic(path, 0);
    assert.equal(x.requests.length, 2);
    assert.equal(x.audio.prepare(path), false);
    await tick();
    if (trigger === "unmute") {
      assert.equal(x.starts.length, 0);
      x.audio.mixMusic(path, 0.4);
    }
    assert.equal(x.requests.length, 3);
    assert.equal(x.starts.length, 1);
    assert.equal(x.starts[0].level.value, 0.4);
  }
});

test("a music-only mute survives switching master off and on", async () => {
  const x = loader({ saved: '{"enabled":true,"music":"off"}' });
  x.events.click();
  x.events.click();
  await tick();
  assert.equal(x.requests.length, 0);
  assert.equal(x.prefs().music, "off");
});
