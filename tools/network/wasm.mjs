import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { loadGuest } from "./guest.mjs";

const { bytes, freshGuest } = loadGuest(process.argv[2] ?? "target/wasm-network");
const hz = 30;
const Trial = freshGuest();
const live = new Trial();
assert.throws(() => live.advance(hz + 1), /at most one simulated second/);
let resumed = new Trial();
function advance(ticks = hz) {
    const expected = JSON.parse(live.advance(ticks));
    const state = JSON.parse(resumed.advance(ticks));
    assert.deepEqual(state, expected, `divergence at tick ${expected.tick}`);
    return state;
}
function apply(input) {
    const command = JSON.stringify({ type: "site", site: 1, input });
    live.apply(command);
    resumed.apply(command);
}
function execute(operation, status, network_id = state.network_id) {
    const command = JSON.stringify({ type: "operate", network_id, operation });
    const result = JSON.parse(live.execute(command));
    assert.deepEqual(JSON.parse(resumed.execute(command)), result);
    assert.equal(result.status, status);
    assert.equal(result.tick, state.tick);
    return result;
}
function events(after) {
    const batch = JSON.parse(live.events_since(BigInt(after)));
    assert.deepEqual(JSON.parse(resumed.events_since(BigInt(after))), batch);
    return batch;
}
function restart() {
    const cursor = state.event_cursor;
    const checkpoint = resumed.checkpoint();
    resumed.free();
    // No world, Rust allocation, or module instance survives on this side.
    resumed = freshGuest().restore(checkpoint);
    advance(0);
    events(Math.max(cursor - 64, 0));
}

let state = advance();
assert.equal(state.tick, hz);
assert.deepEqual(state.sites.map(s => s.layout), ["Express", "Edison", "FirstStreet", "EightBay"]);
assert.deepEqual(state.sites.map(site => site.outlets.length), [2, 2, 3, 8]);
assert.deepEqual(state.sites.map(site => site.arrivals), [1, 1, 1, 1]);
const visit = "visit-00000";
assert.equal(state.sites[0].visits[visit].stage, "drive");
for (let i = 0; i < 45 && state.sites[0].visits[visit].stage !== "seated"; i++) {
    state = advance();
}
const contact = state.sites[0].outlets[0];
assert.notEqual(contact.engaged, null);
assert.equal(contact.wh, 0);
assert.equal(contact.attempt, 1);
const { attempt } = contact.contact;
const charger = contact.charger_id;
assert.deepEqual(attempt.connector.evse.charger, charger);
const grant = { kind: "authorize", visit, attempt, allow: true };
const request = events(0).events.find(e => e.event.authorization_requested);
assert.deepEqual(request.event.authorization_requested, { attempt, visit });
assert.equal(execute(grant, "rejected", "wrong-network").event_cursor, state.event_cursor);
execute(grant, "pending");
execute(grant, "rejected");

state = advance();
const initial = state.sites[0].outlets[0];
assert(initial.kw > 60 && initial.wh > 0);
const session = initial.contact.session;
const started = events(request.sequence).events.find(e => e.location === 1 && e.event.charging_started);
assert.deepEqual(started.event.charging_started.session, session);
const result = execute({ kind: "limit", charger, kw: 60 }, "applied");
assert.equal(result.event_cursor, state.event_cursor + 1);
let before = initial.wh;
for (let tick = 1; tick <= 8 * hz; tick++) {
    state = advance(1);
    const site = state.sites[0];
    const outlet = site.outlets[0];
    assert.equal(outlet.attempt, contact.attempt);
    assert.deepEqual(outlet.contact, initial.contact);
    assert.equal(site.visits[visit].stage, "seated");
    assert.equal(outlet.kw, 60);
    assert(Math.abs(outlet.wh - before - 60 * 1000 / (3600 * hz)) < 0.001);
    assert(Math.abs(site.energy.vehicle * 1000 - outlet.wh) < 0.001);
    if (tick === hz || tick === 5 * hz) restart();
    before = outlet.wh;
}
const measured = events(result.event_cursor).events.filter(e => e.location === 1 && e.event.meter_updated);
assert.equal(measured.length, 8 * hz);
assert.ok(measured.every(e => e.event.meter_updated.power_kw === 60));
assert.equal(measured.at(-1).event.meter_updated.meter_wh, before);
let cursor = state.event_cursor;
let ends = [];
for (let i = 0; i < 90; i++) {
    state = advance();
    const batch = events(cursor);
    cursor = batch.through;
    ends.push(...batch.events.filter(e => e.location === 1 && e.event.charging_stopped));
}
assert.equal(ends.length, 1);
assert.deepEqual(ends[0].event.charging_stopped.reading.session, session);
execute({kind: "stop", session}, "rejected");
restart();
state = advance();
const site = state.sites[0];
assert.equal(site.arrivals, 1);
assert.equal(site.exits, 1);
assert.equal(site.sessions, 1);
assert.equal(site.outlets[0].attempt, 1);
assert.equal(site.outlets[0].receipts, 1);
assert(Math.abs(site.energy.settled - 0.35) < 0.00001);
assert.equal(state.postings, state.sites.reduce((n, s) => n + s.sessions, 0));
assert(state.sites.every(s => s.energy.vehicle > 0));
// Exercise failure paths in the real panic-abort guest. Replace bytes
// inside an exact source asset in a private copy of the linked data section.
// The runner owns these copies. No test hook or file access enters the guest.
const saved = live.checkpoint();
function withEdit(path, marker, replacement) {
    const original = readFileSync(new URL("../../assets/" + path, import.meta.url));
    const offset = bytes.indexOf(original);
    const at = original.indexOf(marker);
    assert(offset >= 0 && at >= 0, `missing source or marker in ${path}`);
    const copy = Buffer.from(bytes);
    assert(Buffer.byteLength(replacement) <= Buffer.byteLength(marker));
    copy.write(replacement, offset + at);
    return freshGuest(new WebAssembly.Module(copy));
}
const map = "maps/02_quick_charge_express.tmx";
const tiles = "tilesets/kilowatt_tiles.tsx";
function returned(message) {
    // A Wasm trap is an exception object, distinct from the Rust error string.
    return error => typeof error === "string" && error.includes(message);
}
for (const [Bad, name] of [
    [withEdit(map, "<map ", "!"), map],
    [withEdit(map, ",94,94", " "), "wrong CSV tile count"],
    [withEdit(map, 'tilewidth="64"', 'tilewidth="00"'), map],
    [withEdit(map, 'width="16"', 'width="99"'), "mismatched terrain"],
    [withEdit(map, 'x="966.667"', 'x="1.0e+40"'), "invalid exit zone"],
    [withEdit(map, 'x="966.667"', 'x="9999.99"'), "gate outside station"],
    [withEdit(tiles, 'tilecount="173"', 'tilecount="000"'), tiles],
    [withEdit("maps/01_first_street.tmx", "<map ", "!"), "maps/01_first_street.tmx"],
    [withEdit(map, "kilowatt_tiles.tsx", "X"), "tilesets/Xilowatt_tiles.tsx"],
    [withEdit(tiles, "<tileset ", "!"), tiles],
]) {
    assert.throws(() => new Bad(), returned(name));
    assert.throws(() => Bad.restore(saved), returned(name));
}
const Changed = withEdit(tiles, 'kilowatt_tiles"', 'X');
new Changed().free();
assert.throws(() => Changed.restore(saved), returned("incompatible layout revision"));
// Decimal commands take the same decoding path as native pump inputs.
apply({ kind: "price", price: 0.5 });
apply({ kind: "limit", outlet: 0, kw: 52.5 });
const decimals = advance(1).sites[0];
assert.equal(decimals.price, 0.5);
assert.equal(decimals.outlets[0].limit, 52.5);
console.log(`Wasm network passed (${bytes.length} bytes). Four layouts, ${initial.kw} → 60 kW, three restores, ${site.outlets[0].wh.toFixed(2)} Wh, one Express sale. Asset errors and revision rejection passed.`);
live.free();
resumed.free();
