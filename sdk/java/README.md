# Kilowatt Tycoon for Java

Run the same Rust company used by the game in a Java 17 application. A company starts with **no protocol adapters, sockets or timer**. Attach the adapters you need, supply time and decide which peer requests to allow.

| Maven dependency | What it supplies |
| --- | --- |
| `com.kwtycoon:kwt-contract:0.1.0-SNAPSHOT` | `Simulator`, immutable records, operations, events, protocol constants and the [JSON Schema](../../spec/embedding.schema.json). Uses only `java.base`. |
| `com.kwtycoon:kwt-runtime:0.1.0-SNAPSHOT` | Includes the contract as a dependency. Runs the headless Rust company and optional OCPP, OCPI and OpenADR adapters in one private Wasm instance via [Chicory](https://github.com/dylibso/chicory). |

These snapshots install into your local Maven repository. The runtime has no renderer, game downloads, Node process or native library. The browser game is a separate client.

## Run a station

From the repository root, use a JDK 17 or 21, Python 3, [Rust](../../README.md#quick-start) and the included Maven wrapper. The first build downloads build tools and dependencies.

```sh
rustup target add wasm32-wasip1
sdk/java/check.sh
```

This builds and installs both artifacts, tests the guest, compiles [Controller.java](example/src/main/java/example/Controller.java) against the contract alone and packages [a separate Maven application](example/pom.xml). The application authorizes one driver, caps the charger at 20 kW, checks the meter and stops the session. [Repair.java](example/src/main/java/example/Repair.java) then breaks a charger and gets it back in service. Rerun either without rebuilding.

```sh
java -jar sdk/java/example/target/station.jar
java -cp sdk/java/example/target/station.jar example.Repair
```

Keep the adjacent `lib/` directory with `station.jar`. To build only the contract, run `(cd sdk/java && ./mvnw -pl contract -am clean install)`. This reads the checked-in schema and skips Rust and Wasm compilation.

For an application that owns the simulation, use this dependency.

```xml
<dependency>
  <groupId>com.kwtycoon</groupId>
  <artifactId>kwt-runtime</artifactId>
  <version>0.1.0-SNAPSHOT</version>
</dependency>
```

## Control a company

```java
import com.kwtycoon.contract.*;
import com.kwtycoon.runtime.Company;

class Depot {
    public static void main(String[] args) {
        try (var company = Company.builder().networkId("depot").site(23, Layout.EXPRESS).build()) {
            var charger = company.equipment().get(0).id();
            var result = company.operate(new Operation.Limit(charger, 20.0, null));
            if (result.status() == CommandStatus.REJECTED) {
                throw new IllegalStateException(result.reason());
            }
            company.step(Contract.TICK_HZ);
            System.out.println(company.eventsSince(0).events());
        }
    }
}
```

- **Choose a site.** `CampaignLocation.QUICK_CHARGE_EXPRESS.layouts()` returns `Layout.EXPRESS` and `Layout.EDISON`. An empty list means campaign only. Assign each site a unique positive ID. Use the installation IDs from `equipment()` for operations.
- **Choose the clock.** Use `build()` for repeatable tests, `at(instant)` for a known UTC epoch or `live()` for wall time. Call `step(ticks)` for fixed steps or `wake(Instant.now())` from one scheduler for 1× play. Each call advances at most `Contract.TICK_HZ` ticks, one simulated second. While `clock.nextTickMs()` is due, service peers and wake again. Use single ticks for decisions that must happen between steps.
- **Read the outcome.** `PENDING` acknowledges a request. Confirm its physical result in the event stream. Pass `null` for `kw` to clear a limit. Named `Operation.Constraint` sources can apply independent limits.
- **Keep one cursor per subscriber.** Read `eventsSince(cursor)` and commit `batch.through()` after processing the whole batch. Start at zero or subscribe from `eventCursor()`. After a gap, `CursorException.range()` gives the retained bounds. Reconcile with current state before advancing past missed events. The journal retains `Contract.EVENT_HISTORY` events.
- **Save privately.** After at least one tick, store `company.checkpoint()` atomically. It includes player tokens, retry history, adapter queues and transaction state. Drain device requests and disconnect sockets before saving a shutdown checkpoint. `Company.restore(saved)` restores the company and its adapters. Reconnect transports and recover your own peer credentials and consumer cursors separately.

The first company compiles the module. Later companies reuse compiled code and keep separate mutable state. Each operation on a company is serialized. Interrupting a calling thread does not cut a call short: the call finishes and the thread keeps its interrupt. If the guest itself traps, the company closes. Restore it from your last checkpoint. Use try-with-resources to release it. Unsigned IDs and counters use nonnegative Java values up to `Long.MAX_VALUE`. Rust checks the narrower ranges and physical constraints.

## Inject faults and send the technician

These calls are for the trusted host. They follow the same [rules as the JavaScript SDK](../../spec/PROTOCOL_INTEGRATION.md#add-drivers-faults-and-the-technician).

```java
for (var active : company.activeFaults()) {
    if (active.fault() == null || active.restarting()) continue;
    var entry = Company.faultCatalog().stream().filter(f -> f.kind() == active.fault()).findFirst().orElseThrow();
    if (!entry.needsTechnician()) {
        company.restartCharger(active.charger());
    } else if (active.incident() != null) {
        var outcome = company.dispatchTechnician(new TechnicianDispatch(active.charger(), active.incident()));
        outcome.refusal(RepairRefusal.class).ifPresent(System.out::println);
    }
}
```

| Call | What it does |
| --- | --- |
| `Company.faultCatalog()`, `Company.vehicleCatalog()` | Every fault kind with its recovery and OCPP codes, and every vehicle model with its connectors. Neither needs a company. |
| `dispatchDriver(arrival)`, `injectFault(fault)` | Queue a driver or a fault on a later tick. Refusals are `ArrivalRefusal` and `FaultRefusal`. |
| `activeFaults()` | Every charger out of order now. `fault()` is null when only `hardware()`, such as `POWER_MODULES_OFF`, keeps it faulted. |
| `restartCharger(charger)` | The player's restart: soft, or hard for a firmware fault. Pass a `ResetMode` to choose. |
| `dispatchTechnician(dispatch)` | Book the open incident within the next day. Add `withWindow(new VisitWindow(from, to))` in ticks or `withPriority(0..255)`. Refusals are `RepairRefusal`. |
| `returnVisits()`, `approveReturnVisit(offer)` | After a failed repair, show the operator `offer.visit().estimatedCents()` and pass the same offer back to approve it. A changed estimate is refused with `VISIT_CHANGED`. |
| `configureScenario(scenario)` | Replace fixture traffic with fixed arrivals, faults and a technician shift. Call it once, before the first step. |
| `setUtcOffset(site, seconds)` | Apply a timezone change on a whole second. |

`CommandOutcome.reason()` is the raw text. `outcome.refusal(RepairRefusal.class)` gives the named value, or empty when the request was not refused. Pass the refusal type listed for the call. `operate` has free-text reasons only.

## Attach protocols independently

The following calls all use the same `company`. Any one can operate alone. Use `new SiteConfig(23, Layout.EXPRESS).withSupervised(true)` when a controller must decide driver admission.

```java
var charger = company.equipment().get(0).id();
var station = company.attachOcpp(charger, OcppVersion.V201);
var cpo = company.attachOcpi(new OcpiConfig().withPush(false));
var ven = company.attachOpenAdr(new OpenAdrConfig("grid", "depot", java.util.Map.of(23L, "bay-23")));
```

| Adapter | Host responsibilities |
| --- | --- |
| `OcppStation` · OCPP 1.6J and 2.0.1 | Provision one per charger before vehicles arrive. Negotiate `version().wireName()`, call `connected()`, send `takeOutbound()` frames and feed incoming text to `receive(frame)`. Handle device requests or call `hostUnavailable(id)`. Check `reachable()` and `offlineReason()` and call `disconnected()` on socket loss. |
| `OcpiCpo` · OCPI 2.3.0 | Authenticate the peer. Configure `withEmsp(...)` to scope its data. The default config is for private simulation. Pass `OcpiRequest` to `handleRequest`, forward HTTP status, headers and `OcpiCpo.responseJson(response)`. Deliver `takeOutbound()` through approved destinations and call `receiveResponse` or `retry`. Use `locations`, `tariffs`, `sessions` or `cdrs` with `new OcpiQuery()` to read typed pages. |
| `OpenAdrVen` · OpenADR 3.1 | Register with a VTN by posting the bodies from `takeOutbound()` and passing created objects to `receiveResponse`. Fetch `OpenAdrPath.EVENTS` with the repeated parameters from `eventsQuery(skip)`. Submit **all pages together** as a JSON array to `receiveEvents`. Missing events cancel previous limits. |

A supervised charger needs one admission authority. Set `station.admission(OcppAdmission.EXTERNAL)` when OCPI or the host decides admission. The company synchronizes attached adapters as it advances. After restoring, use `company.ocppStations()`, `company.ocpi()` and `company.openAdr()`.

Call `commands()` after incoming messages and clock advances. Each `ProtocolCommand` is bound to the originating adapter. Check the authenticated peer and the typed `operation()` before calling `allow()` or `deny()`. The guest claims the original operation and returns the outcome to the adapter in one call. A stale or duplicate decision fails. Inspection alone leaves the operation in the checkpoint.

See [a single transaction across all three protocols](runtime/src/test/java/com/kwtycoon/runtime/ProtocolTest.java), [supported operations](../../spec/PROTOCOL_SUPPORT.md) and the [Java WebSocket example](example/steve/SteVeCheck.java). For the optional live test on Linux, install Docker Compose, OpenSSL and GNU `timeout`, then run `sdk/java/example/steve/check.sh`. It starts [SteVe](https://github.com/juherr/steve-ocpp-csms-image) and MariaDB on an isolated network, exposes a random loopback port, checks a real-time 20 kW transaction against the database and tears down the containers.

## Connect the browser game

The Java SDK can serve an existing company through `company.players()`. Authenticate each tab, issue a private token and expose only the player calls. Check `compatibilityJson()` against the loaded game's `game`, `interface`, `tick_hz` and `layout_revisions` before `join`. Pass the game request to `pollJson` and send the response only to its tab. Call `leave` on disconnect. Keep operator calls, credentials and checkpoints private.

For a local two-tab demo, the [Java host](example/src/main/java/example/GameHost.java) owns the simulation and the existing Node example serves the page over loopback. Use a compatible unpacked web build or [build the web pair](../../README.md#wasm). After `sdk/java/check.sh`, run from the repository root.

```sh
node examples/connected/native.mjs target/kwt-game-web sdk/java/example/game-host.sh
```

Open the printed URL in two tabs. The example admits any local user. Replace that policy before deployment. With the matched web pair and the [browser test prerequisites](../../spec/ARCHITECTURE.md#small-verification-loops), exercise control handoff and a lost reply.

```sh
KWT_JAVA_HOST="$PWD/sdk/java/example/game-host.sh" \
  node --test --test-name-pattern='Java Wasm company' v2/tests/embedded-3d.mjs
```

Override `KWT_GAME_DIST` and `KWT_HOST_ARCHIVE` for alternate package paths. Set `KWT_BROWSER=firefox` for Firefox.

## Develop and sign locally

- Run `(cd sdk/java && ./mvnw test)` during iteration. The [generator](contract/generate.py) writes under `contract/target`. It stops the build on a schema definition with no Java type unless `SKIPPED` lists it. Edit the Rust types and follow the [shared schema workflow](../../tools/network/README.md#changing-the-embedding-contract) to change the contract. The [WASI guest](../../examples/wasi_company.rs) shares the normal Cargo cache.
- Run `sdk/java/check.sh -Psign -Dgpg.keyname="$FINGERPRINT"` for detached signatures. To also package and verify a committed snapshot on Linux, use `sdk/java/bundle.sh "$FINGERPRINT"` with GnuPG, `gpgv` and `sha256sum`. It prints a new directory under `target/`. Confirm the signer fingerprint independently before trusting a bundle. Neither command publishes anything.
- The SDK is [GPL-3.0-only](../../LICENSE). The [project notice](../../NOTICE.md) and license are included in each binary JAR. Keep the matching source archive with the signed files. It includes the Rust guest, maps, workspace manifests, lockfile, Java generator and build scripts needed to rebuild the Wasm runtime. The Apache Maven wrapper has its own [license](.mvn/wrapper/LICENSE) and [notice](.mvn/wrapper/NOTICE).
