# Kilowatt Tycoon · Site import v1

## Try it without a server

Unzip the kit. Open `chrome://extensions`, enable **Developer mode**, choose **Load unpacked** and select the **extension** folder. Click the Kilowatt Tycoon extension action to open the demo list. It needs WebGL 2 and WebAssembly. It has no SaaS permissions.

* **Riverside Service Plaza** has two faults. Choose **Garage** on Bay 02 or press **J** to see the exposed wires on cable B. Choose **Repair as Mallard**, then **Bring cart to bay 02** and press **G** for hints. You can also press **T** on the quote to call a technician. The other station's firmware fault is independent.
* **Lakeshore Depot** has 20 cabinets and 19 occupied bays. Choose traffic **Off** before opening it. Select DC-01 for the 350 kW rating, 120 kW limit and 85 kW opening request.
* Click the counts above the game to see the import report. Switching locations, restarting or refreshing creates a fresh temporary game.

## Use the game in your plugin

1. Copy `extension/game/` intact to `game/` in your extension root. Use your own manifest and worker. The [plugin guide](docs/BROWSER_PLUGIN.md#connect-the-extension) contains the MV3 settings.
2. Bundle `sdk/index.mjs` into your content script. Call `mountSite(frame, chrome.runtime.getURL('game/index.html'), readSite, onEvent)`. The callback reads one sanitized site through your worker. Run `validateSnapshot(site)` before returning the original site.
3. Start with [one charger](sdk/contract/v1/fixtures/valid-location.json), [a session](sdk/contract/v1/fixtures/valid-session.json), [a cut and a theft](sdk/contract/v1/fixtures/valid-cables.json) or [other faults](sdk/contract/v1/fixtures/valid-faults.json). The session fixture has a fixed historical timestamp. Use a fresh source reading to test live kW.
4. Wait for `kwt:started`. Compare the actual counts, positions, warnings and faults. Handle `kwt:error` by code and field. Call `close()` on the returned handle to end a run.

See the [CSMS recipe](docs/CSMS_INTEGRATION.md), [messages and limitations](docs/BROWSER_VIEWER.md), [snapshot schema](sdk/contract/v1/snapshot.schema.json), [message schema](sdk/contract/v1/messages.schema.json) and [TypeScript definitions](sdk/contract/v1/index.d.ts). `BUILD.json` records hashes of the game binary and contract files.
