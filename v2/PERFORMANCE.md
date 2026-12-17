# V2 browser performance

A browser player can select an operator, enter a name or request Continue during the engine download. The station must accept input while it builds the district. A progress message acknowledges a press. It cannot establish that the station is playable.

## Minimum release criteria

Test a release build on hardware-accelerated Chromium with a fresh browser profile. For new and saved companies, run the regular menu route three times locally and at 50 Mbps, and the early launcher route three times at 25 Mbps. Add 40 ms of latency to each throttled route. Report misses on individual runs along with the medians. Check a physical phone and integrated desktop graphics before declaring support for those devices.

| Signal | Minimum | Check |
| --- | --- | --- |
| Play to usable choice | Under 5 seconds | Visible, enabled operator choices or Continue with real pointer input. Track the full in-game menu separately. |
| Response to a press | Within 100 ms | Original event timestamp to drawn change or acknowledgement, with no retries |
| In-game Start or Continue to usable lot | Within 500 ms | Foreground built, perspective camera active, tutorial controls or recovered cash and Start Day control visible |
| Setup, entry and panning | At least 30 FPS in each segment | At least 95% of drawn frame intervals at or below 33.34 ms, no gap above 100 ms |
| Background work | Investigate tasks over 50 ms | Report main-thread long tasks separately from missed frames |
| Native | Same responsiveness floor, aim for 60 FPS | Use a foreground release build at 1600 × 900 and the display’s real pixel density |

The 500 ms handoff ceiling starts at the press for an already running game. For early submissions report both the full press-to-lot wait and how much of it remains after the engine is ready. An early click cannot shorten the transfer itself. Investigate increases above 24 MB to choice, 60 MB through the first purchase and pan, or one million submitted triangles per typical pan frame.

## Split startup work on the web

Measured December 16, 2026. These results use the same Mac, Chromium, HTTP server, 40 ms latency and First Street actions as the early setup measurements below. Each 25 Mbps column shows the median of three cold runs. Single runs at 50 Mbps are spot checks.

| 25 Mbps | New company | Continue |
| --- | ---: | ---: |
| Usable choice | 172 ms | 177 ms |
| Press to visible confirmation | 6 ms | 35 ms |
| Navigation to playable lot | 7.65 s | 7.70 s |
| Earlier navigation to playable lot | 7.80 s | 7.87 s |
| Engine ready to playable lot | 280 ms | 378 ms |
| Entry FPS / p95 frame | 108 / 13.0 ms | 108 / 11.9 ms |
| Earlier largest gap per launch, median | 490 ms | 494 ms |
| Largest gap per launch, median | 370 ms | 358 ms |

All six early submissions passed the choice, handoff and gameplay checks. At 50 Mbps the early routes reached playable lots in 4.70 and 4.82 seconds. The normal menu appeared at 4.63 and 4.55 seconds. These timings are for the startup build before the later Dirtworks and optional quality changes.

**Loading still misses the 100 ms interaction goal.** The worst gap during engine startup fell from 517 to 370 ms. In a separate test, two of three presses timed to overlap engine initialization took over 100 ms to acknowledge (219, 87 and 262 ms). All three reached the correct company. These stress probes use real mouse events with the pointer positioned before the WebAssembly download finishes. Measure this separately from pressing as soon as the form appears.

### Final regression checks

The build with both quality modes passed 21 Chromium tests and 9 WebKit startup and purchase tests on the Mac using an emulated landscape iPhone viewport. The purchase tests passed six additional runs with models and station art blocked. They wait for the selected build tool before projecting the pad. The previous test could use a landmark from before the drawer moved the camera. Each test still sends one purchase press and requires a $3,000 deduction. The WebAssembly and TypeScript checks passed. Rust reported 803 passes and three ignored tests.

On the final build, one cold run per path at 25 Mbps reached choice in 192 and 170 ms, then reached the lot at 7.69 and 7.77 seconds from navigation. The longest launcher gap reached 371 ms at 25 Mbps and 471 ms at 50 Mbps. The 50 Mbps runs reached the lot at 4.69 and 4.83 seconds. Each pair is New Game followed by Continue. The full art directory is excluded from these default runs. All 30 full models matched their gzip copies.

### Keep the split maintainable

1. Keep the normal game plugin order. The browser uses Bevy's first three updates to prepare the PreUpdate, Update and PostUpdate schedules separately. First keeps time and messages moving during these frames. The original schedule order, including plugin additions, is restored before normal play. The profiler records each boundary under `startup` in its JSON. These intervals include rendering and waits between frames.
2. In the browser, build each specialty vehicle once, the first time it appears. Its body, door, wheels and optional accessory stay together in `Assembly::new`. Native builds prepare all seven families before recording. All 256 possible color channel values use Bevy's own sRGB conversion.
3. Bundle menu and map dependencies in `start-*.bin`. The 54 charger and effect sprites in `station-*.bin` are available to both cameras. Their request waits for the lot to draw and uses the existing decode queue. The startup transfer fell from 2.99 to 2.04 MB compressed. The two packs contain exactly the original 376 files. Each pack has its own content hash. Both reuse the same parser, gzip retry and individual asset fallback. When changing a family, update `station_sprite` in `v2/live/web_assets.rs` and the bundle filter in `tools/pack_web.mjs` together. The entry tests hold the second pack and all models until a real charger purchase succeeds.

In the first long task, specialty vehicle construction previously appeared in 78 of 315 New Game samples and 90 of 335 Continue samples. After the change all traffic combined appeared in just 17 of 215 and 17 of 259 samples respectively. In Garage practice, first pickup construction appeared in three samples around 4.53 seconds. That interval stayed below 34 ms. A separate frame during practice reached 178 ms around 3.92 seconds.

WebGL pipeline setup appeared in 144/240 and 174/290 samples during the first full update. Spreading the warm-up meshes across additional updates gave two entry gaps over budget (111 and 104 ms) during concurrent work. That variant is excluded. The next profiling target is the first frame's pipeline creation and program linking. Keep the first purchase, tutorial skip and operator arrival in every comparison.

### Optional full browser art

Use `?quality=full&mute=1#play` to load original models and textures, standard forward materials, environment lighting and directional shadows. Try `?dirtworks=film&quality=full&mute=1#play` or `?dirtworks=1&quality=full&mute=1#play`. Remove `quality=full` to return to the quick path. This is a launch option. Full scenes take longer to load and cost more GPU time. Native rendering remains independent.

The staging hook copies the runtime tree before simplification. Full art lives in a separate `full/v2/` directory and adds about 436 MiB to the distribution. The quick path never requests those files. Install the pinned v2 Node dependencies to generate both qualities. The Rust-only fallback already serves original models. The two ports in a local comparison have independent browser save slots.

### Where to split the engine

* A cold start builds Bevy plugins and the renderer, prepares system schedules, loads the station assets and compiles WebGL programs. The main costs measured here occur before customer routing starts. The WebGL window must exist before the renderer's asynchronous adapter request runs. Yielding after plugin registration but before Winit started failed that test.
* Keep gameplay actions and save restoration together. In an isolated [Binaryen module splitting](https://emscripten.org/docs/optimizing/Module-Splitting.html) experiment, we traced New Game, Continue and an idle menu. Startup touched 12,109 functions. By the first lot the two playable paths had touched 32,093 and 32,263 functions. The resulting compressed parts were 10.23 and 8.84 MB, up from 17.59 MB for the original single download. At 25 Mbps New Game drew the lot in 5.94 seconds, but Skip Tutorial called three functions in the unfinished part. This experiment is excluded from production. Adding another path would otherwise require updating the trace and validating the boundary again.
* The browser can reuse compiled [WebAssembly.Module](https://developer.mozilla.org/en-US/docs/WebAssembly/Reference/JavaScript_interface/Module) code. A running game also depends on the current canvas, audio, GPU and save slots. [Wizer's initialization restrictions](https://github.com/bytecodealliance/wizer) exclude ordinary browser imports. Prefer build-time work on independent data such as art and meshes. Keep runtime handles and player state local to the current session.

## Earlier browser setup on First Street

Measured December 16, 2026 in release mode on an Apple M2 Pro with 32 GB, Chromium 149.0.7827.55, ANGLE Metal WebGL2, 1280 × 720 at DPR 1. Each 25 Mbps result is the median of three fresh browser launches with 40 ms added latency on a local Node HTTP/1.1 server. New and saved companies were alternated. The comparison kept the game content fixed while other development continued. The control used the previous launcher with the early handoff disabled. The final build also prewarms the eyelid shader and defers hidden landing page images.

| At 25 Mbps | New company | Continue |
| --- | ---: | ---: |
| Previous first choice | 7.69 s | 7.70 s |
| **First usable choice during download** | **188 ms** | **172 ms** |
| Submit to visible acknowledgement | 6 ms | 30 ms |
| Press to playable lot, including download | 6.53 s | 7.25 s |
| Engine ready to playable lot | 265 ms | 351 ms |
| **Navigation to playable lot** | **7.80 s** | **7.87 s** |
| Previous navigation to playable lot | 8.82 s | 8.29 s |
| Entry FPS / p95 | 113.4 / 10.9 ms | 111.2 / 11.7 ms |
| Worst frame after engine readiness, all runs | 78.1 ms | 47.3 ms |

The early controls worked before the engine response finished in all six runs. The new-company route chose Ant, entered a name and started a company. Artwork filled in at a median of 403 ms. The choice was usable earlier because each operator's name and benefit were already visible. Continue used the checked-in First Street save and checked the $997,000 balance. Both paths accepted placement input. Test pauses put Start at about 1.28 seconds and Continue at 0.62 seconds. The longer wait after Continue reflects the earlier press.

**The five-second goal applies to the first decision.** The 17.59 MB compressed engine still sets a floor on slower connections. The largest refresh gap during startup was 517 ms. The longest main-thread task was 513 ms. The launcher remains on screen during this work. A click or keystroke arriving during initialization could still wait. Input and frame checks during selection and after engine readiness passed all six runs. The original 500 ms press-to-lot target cannot be met while the engine is downloading.

A separate 50 Mbps check with 40 ms latency reached the early choice in 162 ms for New Game and 158 ms for Continue. The stations were playable in 4.84 s and 4.88 s from navigation respectively. These were single runs.

### Startup behavior and coverage

* The launcher uses the three operator portraits, functional radio controls and a name field. Full menu preserves access to previews, weekly challenges and company management. The untouched launcher automatically yields to the game menu. Editing keeps the form and cursor in place across engine startup. The classic game and direct recording and practice links bypass the form.
* Only the game validates saves. The launcher looks for a recognizable slot header, holds one request in memory and cannot authorize replacement. A new start requires an empty or disabled slot. A rejected choice returns to the regular menu. The normal tutorial and save handlers perform the handoff.
* In the initial trial, the first Ant arrival produced a 203 ms frame with an extra WebGL program for eyelid morphing. The renderer now initializes that program during loading. The final runs showed no new program at Ant arrival. Driver caches can survive fresh browser contexts.
* The tests in `tests/e2e/specs/early-launch.spec.ts` block the engine response and check a custom name and operator in the first checkpoint, Continue from the second slot, a damaged save, a save arriving during download, and an edit spanning canvas creation.

* The regular 50 Mbps menu route still reached the full picker and Continue in 4.70 seconds each. The corresponding in-game presses reached a usable lot in 116 and 236 ms. All 15 targeted browser tests passed, including the five new launcher scenarios. The WebAssembly and TypeScript checks passed along with 799 Rust tests. Three Rust tests were ignored. The phone checks used an emulated landscape iPhone viewport on the Mac.

### CPU findings

Two separate instrumented runs used Rust symbols verified against a byte-identical WebAssembly binary. They ran alongside other checks, so their timings are excluded from the six release measurements. New Game recorded a 112 ms frame behind the launcher during handoff, exceeding the 100 ms ceiling in this additional run. The samples included shader work and the first save checkpoint. Continue stayed within the handoff budget.

* In the initial engine task, 78 of 315 New Game samples and 90 of 335 Continue samples included special-vehicle construction. The game creates bodies, wheels, trailers and connector detail up front in `v2/live/traffic/special.rs`. Prepare these by vehicle family on demand or pre-bake the geometry. Check first arrivals before removing eager work.
* In the next long task, Bevy schedule initialization appeared in 142 of 476 New Game samples and 155 of 431 Continue samples. Profile system registration and first execution separately before splitting schedules. These are inclusive counts and can overlap.

## Previous station-first measurements

Measured December 16, 2026 on an Apple M2 Pro, 32 GB, Chromium 149.0.7827.55 with ANGLE Metal WebGL2 at 1280 × 720 and DPR 1. The local server was Node HTTP/1.1. A snapshot kept concurrent game content changes fixed while iterating. The earlier baseline used `f28ee3c` with the earlier performance changes. New content and the stricter station probe make this a comparison of user experience across builds.

**All 12 runs passed the timing criteria.** The table gives medians of three runs per row. Feedback and playable lot are measured from the same Start or Continue press. Entry covers the handoff, immediate station interactions and background work up to panning. The final column is the largest entry gap in any of the three runs.

| Route | Usable choice | Feedback | Playable lot | Entry FPS | Entry p95 | Worst gap |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| New, local | 1.96 s | 62 ms | 128 ms | 96.4 | 18.8 ms | 57.0 ms |
| Continue, local | 1.97 s | 42 ms | 250 ms | 89.4 | 17.0 ms | 55.5 ms |
| New, 50 Mbps | 4.71 s | 64 ms | 129 ms | 104.0 | 15.2 ms | 57.2 ms |
| Continue, 50 Mbps | 4.70 s | 42 ms | 235 ms | 99.2 | 17.3 ms | 54.3 ms |

Across all 12 runs, the slowest choice appeared at 4.886 s, the slowest press registered in 65.2 ms, and the slowest handoff took 277.1 ms. The lowest entry average was 86.6 FPS. The largest p95 intervals were 10.4 ms during setup, 20.2 ms during entry and 15.2 ms during panning. One throttled Continue run recorded two main-thread tasks of 51 and 52 ms during restoration. There were no other reported long tasks from the menu through the end of the pan.

| Local comparison | First pass | Station first |
| --- | ---: | ---: |
| New company, median worst entry gap | 670 ms | 54.7 ms |
| New company, Start to 3D | 729 ms | 128 ms |
| Saved company, Continue to 3D | 1,070 ms | 250 ms |
| New company, setup FPS | 27.1 | 119.1 |
| New company, picker | 1.82 s | 1.96 s |
| New company, requests initiated before choice | 28 | 26 |
| Bytes initiated before choice | 23.0 MB | 21.6 MB |
| New company, bytes through pan | 54.7 MB | 36.3 MB |
| New company, median triangles per pan frame | 840,000 | 400,000 |
| New company, median draw calls per pan frame | 408 | 213 |

The previous 3D probe checked camera and UI state. The new probe also requires a foreground draw signal. Local picker time increased about 140 ms as the renderer started preparing station programs earlier. Both paths linked 16 programs before the picker. New games linked zero from Start to the lot and two later. Continue linked one before the lot and one later.

Four additional local runs passed. With the usual pauses removed, Start reached the lot in 136 ms and Continue in 264 ms. Short taps took 63 ms and 44 ms respectively to register. The longest gap across these four runs was 59 ms. Separate tests blocked every GLB request indefinitely through the first purchase. Both routes still accepted a Level 2 charger on a projected pad and deducted exactly $3,000.

In all six throttled runs, fleet downloads began 0.67–0.82 s after the lot became usable and all six vehicles finished downloading 2.51–2.68 s after entry. The local route transferred 36.3 MB for a new company and 36.7 MB for Continue. Asset checks compared 30 staged models with their source files, including node, material and animation names, primitive counts, morph targets and all vehicle indices. The staged fleet retained all 597,404 triangles.

## Station rendering changes

* The earlier local new company run had a median worst entry gap of **670 ms**. A repeat with program tracing reproduced 675 ms, linking 14 programs in one frame. Some generated fragment shaders exceeded 90 KB. On first use, the driver blocked several individual `getProgramParameter` status checks for over 300 ms each. On Continue, an environment map arriving late could trigger a second round of specialization.
* The web renderer now shares vertex inputs and compact lighting across the station, pavement, foliage and equipment. It initializes the common layouts including character skinning during engine loading. The station keeps the sun, local lamps and lit charger pads. Web trades away directional shadows, wind animation, detailed surface noise and several material maps. The web turntable keeps its articulated figures. Native retains its original source models, deferred materials, lighting, full scenery and previews.
* The playable batch gets first use of the renderer. Street geometry and the two rows of shops follow on separate updates. A grid change preempts decoration. Fresh districts discard their predecessors’ unfinished jobs.
* The startup pack contains the ground textures, menu art and map dependencies. It skips map reference sheets and overhead vehicle and prop sprites. Those sprites load on a camera switch. The service model can download early to preserve retry behavior. Its decode waits for entry. The selected operator loads on the station or an explicit preview. Other models and cards follow in a paced queue that leaves room for input and GPU uploads. The build keeps prefiltered foliage mips and strips nonessential embedded maps and tangent buffers. Vehicle vertex and triangle order stay intact for doors and baked shading.
* Native and 2D launch settings are separate. A browser 3D session uses Winit’s animation-frame redraw path when focused. The previous timer competed with browser refreshes.
* Separate Chromium CPU captures used a symbol map from a byte-identical optimized WebAssembly binary. From press to usable lot, WebGL shader and program status checks appeared in zero of 97 samples for New Game and six of 189 for Continue. The previous new company profile had 268 such samples. Terrain code appeared in 16 and 18 samples, respectively. These counts include callees and can overlap. They show where the thread waited or worked, without measuring GPU utilization.

## Remaining risks and next checks

1. The launch screen still covers synchronous engine initialization and shader warm-up. The longest main-thread task during loading was 579 ms in the previous station-first measurements. The first local launch of that earlier build reached the picker in 2.02 s with a 58.4 ms maximum entry gap. Driver caches may have carried across builds. A development run with new shader sources had a 498 ms frame gap behind the launcher. Verify a genuinely cold GPU cache on a phone. If the launcher stalls visibly, profile engine initialization and spread program preparation over more loading frames.
2. At 25 Mbps the compressed engine alone needs about 5.6 seconds of transfer. Compare smaller release builds and profile engine instantiation separately from startup shaders. Check input that lands during initialization and the time from a queued click to the lot.
3. Recheck a larger save, opening a shift, the first customer, a site switch, and battery use on a high-refresh display. The focused game can render at display refresh. Test native responsiveness separately before changing its rendering quality.

## Previous station regression checks

The WebAssembly build check, 790 Rust tests (three ignored), TypeScript checks and 10 targeted browser tests passed. The landscape iPhone viewport was emulated in Chromium on the Mac. Browser coverage included startup fallbacks, damaged downloads, retry, operator inspection, camera switching, building, selling, Continue and starting a shift.

The native smoke, onboarding and lighting scenarios passed with the full renderer in a hidden development build. These functional checks use a controlled simulation clock. They do not establish foreground native frame rate.

## Reproduce

From the repository root, use Node 22.12+ and the pinned Trunk version in the root README. Use an otherwise idle machine. The old Vite showcase runs a different game loop.

```sh
npm ci --prefix v2
(cd v2 && npx playwright install chromium)
trunk build --release
mkdir -p target/perf
python3 -m http.server 8080 --bind 127.0.0.1 --directory dist
```

In a second terminal, run the same route with and without network emulation. Match the HTTP server across revisions. Local server implementations can affect the timing of small requests.

```sh
EARLY=1 MBPS=25 STRICT=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/early-new
EARLY=1 RESUME=1 MBPS=25 STRICT=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/early-continue
PRESS_AFTER_WASM_MS=540 MBPS=25 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/during-init
PRESS_AFTER_WASM_MS=95 RESUME=1 MBPS=25 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/resume-init
node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/local
MBPS=50 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/network
RESUME=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/resume
RESUME=1 MBPS=50 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/resume-network
QUICK=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/immediate
TAP=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/quick-click
CPU=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/cpu
STRICT=1 node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/gate
```

The script writes JSON and reports missed budgets. Set `STRICT=1` to enforce the timing criteria. `EARLY=1` is for throttled runs. It requires the form to be submitted before the WebAssembly response finishes. Set `PRESS_AFTER_WASM_MS` to send the press from Node after the engine response finishes. A valid probe must land before the engine is ready. The profiler reports the actual offset and includes the longer setup interval in the frame checks. Use the default route for the full menu. Keep each run in its own output file. CPU mode also writes a DevTools CPU profile. Take screenshots with `SCREEN=1` separately from timing runs. The default route holds each press until the game responds without retrying. Tap mode sends down and up together. Quick mode removes pauses before actions. Combine either with `RESUME=1` to check Continue. The default run uses a new muted company, chooses an operator, enters First Street, skips the tutorial, buys one Level 2 charger and pans for three seconds. Resume mode seeds the browser with the checked-in First Street save, chooses Continue and verifies that the recovered balance is $997,000. It selects the build tool, checks for projected pad hints and cancels. It never accesses a player’s saved company.

Launch timing begins at navigation with `#play`. The early route samples the visible launcher on browser animation frames. Its operator and submit timings require the actual radio selection and visible confirmation respectively. The early trace records the largest refresh interval through launch, including synchronous engine work. A frame ending at engine readiness belongs to startup. A frame straddling that boundary contributes only its remaining time to handoff. The probe counts browser refreshes with WebGL draw submissions. The first station sample requires WebGL draws, a perspective view, the first animation frame after the lot was built, and the appropriate controls. Continue must also have the expected cash and Start Day button. The test in `tests/e2e/specs/station-entry.spec.ts` independently verifies a purchase during stalled model downloads. These are proxies for visible changes. They do not measure the physical display. A fresh browser context resets game data and HTTP cache. The operating system may reuse driver shader caches. Report a cold first run separately. Network bytes count completed same-origin resource bodies, excluding headers and the navigation document. Assets still downloading when the route ends are excluded.

To inspect Rust function names, generate a symbol map with the same Binaryen version and options as Trunk. The following was verified with wasm-opt 123 and the current `data-wasm-opt="1"`. Use the map only if the optimized files compare byte for byte. Compiler inlining and merged functions still affect attribution.

```sh
wasm-opt -O1 target/wasm-bindgen/release/kilowatt_tycoon_bg.wasm \
  --symbolmap=target/perf/release.map -o target/perf/mapped.wasm
cmp target/perf/mapped.wasm dist/*_bg.wasm && \
  CPU=1 SYMBOLS=target/perf/release.map node v2/tools/profile-web.mjs http://127.0.0.1:8080 target/perf/named
```

For native timing use `KW_PROFILE_FRAMES=1 cargo run --release --locked --features v2 --bin kilowatt_tycoon -- --3d --mute`. The optional probe prints five-second wall-clock windows, including the worst interval and number above 100 ms. Keep the window active. The hidden verification harness checks rendering and gameplay with a controlled simulation clock and is unsuitable for a foreground FPS claim.
