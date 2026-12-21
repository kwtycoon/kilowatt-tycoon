# Return visits and saves

The game keeps one local company. The 3D and overhead views share the
[same save system](../src/save.rs).
The Quick Charge Express showcase uses a temporary company.

## Resume a company

1. Build a station. The game saves changes while the station is closed.
   **Menu → Save now** requests an immediate checkpoint. **Start day** saves
   the opening layout, prices and accepted bookings before time starts moving.
2. During service the menu shows which morning is recoverable. Quitting or
   confirming **Leave shift** rolls back the open shift, including any sales,
   purchases, repairs or incidents since opening. You can play that shift again.
   Using browser Back to visit the landing page pauses a running shift.
   **Return to game → Resume** continues it in the same tab without a reload.
3. At closing, read the report and look for **Saved on this device**. It is
   safe to quit directly from this screen. **Continue** and a later
   **Continue company** both open the same next morning at the same site.
4. On the web, **Return to game** loads the game. **Continue company** shows
   up once a checkpoint passes validation. **New game** asks for confirmation.
   You can return to your old company until the new company's first successful
   save. Time away never advances the company or incurs a bill.

The [checkpoint](../src/save/snapshot.rs) includes the profile, operator,
achievements, tutorial, preferences, calendar, cash, ledger, reputation,
history, owned sites, active site, grid, upgrades, strategy, storage, carbon
price, hardware, individual cable wear, faults, outstanding tickets, fleet
contracts and customer relationships. Stable site and equipment IDs reconnect
repairs and assignments when Bevy creates new entities. Camera poses, live
traffic, the protocol viewer's rolling logs and unfinished weekly runs are
temporary.

[Settlement](../src/states/mod.rs) finishes before the closing checkpoint.
Both paths use the same [morning transition](../src/states/day_end/interactions.rs)
and a single carbon quote. Retrying the write or reopening a saved morning
never settles another payment, changes a verdict or posts that report again.
A late reply from the company leaderboard can add the player ID to the same
checkpoint. Open support tickets keep their remaining service time across
midnight, even if you quit on the report.

## How to earn regulars

The report previews one job for the property you just ran. The invitation
waits there if you visit another station. [Planning](../src/returns/planning.rs)
checks usable chargers, vehicle compatibility, worn leads, transformer and grid
limits, travel and handling time, and commercial fleet windows. The morning
card lists how many customers to expect, their energy needs and the deadline.

| Station | Customer | Requested energy per vehicle | Reward |
| --- | --- | --- | --- |
| First Street Station and QuickCharge Express | Night Owl Cabs | 28 kWh | Taxi stand |
| Central Fleet Plaza | Sunrise Utilities | 36 kWh | Crew stop |
| Scooter Alley | Lotus Couriers | 1 kWh | Courier stop |
| Breakwater Marina, water | Harbour Water Taxi | 40 kWh | Water taxi stop |
| Breakwater Marina, road | North Shore Campers | 32 kWh | RV stop |

Scooter Alley can also serve cabs when only car bays fit the job. At the
marina the planner checks the slips first. A trial ranges from one to six
vehicles. Choose **Take booking** before opening. Arrivals start at midnight.
[Drivers](../src/returns/dispatch.rs) enter, park, plug in and pay the posted
retail price. Only fully charged visits completed by the cutoff count.
[Commercial fleet contracts](GAMEPLAY.md#fleet-contracts) keep their own payments and statistics.

A successful trial earns a visible stop in 3D. Up to two regulars return on
later mornings when the station can serve them. **Skip** waives this visit
and keeps the relationship. If a driver misses the deadline, the report
explains the shortfall and another opportunity can follow.

After a breakdown you may get a recovery goal instead. **Show charger**
selects the affected bay and brings it into view in 3D. Opening the job
spends no money. For a fault that needs parts, choose **Repair with Doc**
(or your current operator) to approve the displayed price, or dispatch a
technician. Parts for a solo repair are billed when the work finishes.
If you send an operator before opening, wait for them to reach the charger
before quitting. The morning save keeps their assignment at the unit.
Walking routes are temporary. Work progresses during service.

## Weekly challenge

Weekly challenges are hidden in the player menus. The isolated native
[return check](../v2/live/return_test.rs) still enables the challenge menu
to verify that scores and company checkpoints stay separate.

The [calendar](../src/weekly/calendar.rs) rotates through five stations each
Monday at 00:00 UTC. The current week fixes the starting equipment, operator,
budget, weather and departure schedule. Run three in-game days. Everyone gets
the same manifest, with random incidents, ordinary demand and other contract
offers switched off. Building, power sharing, charging time, handling and cable
wear still matter. A boat needs a slip and an RV needs a road bay.

During a challenge the simulation advances at most 50 milliseconds per
rendered frame before applying the in-game speed. On a slow device a shift
can take longer to play. This gives vehicles time to clear the entrance,
park and connect before the next arrival. Leaving the event restores the
normal simulation timing.

The [score](../src/weekly.rs) counts fully paid, on-time departures. Summed
operating profit to the cent breaks ties. Only an improved, completed run
updates that week's local best. The challenge screen shows the result. No
weekly score goes to the company leaderboard. **Previous week** offers four
past events for practice. Ending an attempt or closing the game discards its
in-progress station. Neither practice nor a scored attempt changes the company.

## Game updates

Solo companies use `KWT5`. The campaign stores the [engine weather](../crates/kwt-engine/src/weather.rs)
directly in `environment.weather`, including the temperature and two forecast
periods. During development, only the current format is supported.
Continue checks the calendar, ledger, sites, installed equipment and active
jobs before opening a company. Opening or inspecting it keeps
both copies untouched. After an edit, the next checkpoint writes the other
slot. Sound preferences and weekly scores are independent of company saves.

An earlier format does not enable Continue. Start a fresh company and confirm
a manual save to replace unreadable copies. A newer format or an intact
latest record that fails validation protects both slots against writes.
Use a matching build to continue a different format.

## Storage and recovery

| Platform | Location |
| --- | --- |
| macOS | `~/Library/Application Support/Kilowatt Tycoon/` |
| Windows | `%LOCALAPPDATA%\Kilowatt Tycoon\` with `%APPDATA%` as fallback |
| Linux | `$XDG_DATA_HOME/Kilowatt Tycoon/` or `~/.local/share/Kilowatt Tycoon/` |
| Browser | Local storage for the current browser profile, scheme, host and port |

For a native backup, close the game and copy the folder. To check a backup
safely, point `KW_SAVE_DIR` at a copy. Set `KW_NO_SAVE=1` to start a native
session without reading or writing saves. A different browser, device or
server address has separate storage. Clearing site data or closing a private
browser session can remove progress. There is no cloud sync.

The [storage layer](../src/save/storage.rs) alternates between
`kwtycoon.company.a` and `kwtycoon.company.b`. Weekly records use
`kwtycoon.weekly.a` and `kwtycoon.weekly.b`. Each versioned record has a
sequence number, checksum and compressed payload. The game checks the write
before confirming it. Native builds use a lock and rename a temporary file.
Keep both generations together when making a backup.

- If one generation is damaged, the newest valid copy loads with a recovery
  notice. Two unreadable company copies require explicit replacement. A newer
  format stays protected.
- If storage is full or blocked, keep the game open, free space or enable site
  storage and use **Retry save** or **Retry score**. Avoid clearing this site's
  own data. Leaving after a failed write can lose the unsaved changes.
- If another window has saved the company, reopen the latest checkpoint.
  Simultaneous company edits cannot be merged. A weekly attempt checks the
  latest stored best again before writing its score.

### When changing saved fields

1. Update [the writer](../src/save/storage.rs) and [the launch hint](../assets/js/launch.js)
   together when the company format changes. Keep validation strict. Skip a
   field only when a current writer can legitimately omit it.
2. Refresh the [First Street](../src/save/tests/fixtures/first-street.kwt) and
   [Marina](../src/save/tests/fixtures/marina-ant.kwt) fixtures with disposable
   companies. Include a job in progress and a known parts charge.
3. The [recovery tests](../src/save/tests/recovery.rs) compare parsed JSON
   across a write and cold start. Check backup rotation, unsupported formats,
   interrupted writes and an attempt to save from a stale tab.

## Verification

Run from the repository root. The native return test uses a temporary folder,
two separate processes, a hidden window and silent audio. It exercises an
interrupted booking, a paid trial, regulars, a challenge exit, all three
challenge days and a final comparison of both company files.

```sh
cargo test --locked --features v2 --lib save::
cargo test --locked --features v2 --lib returns::
cargo test --locked --features v2 --lib weekly:: -- --include-ignored
v2/tools/verify-live.sh preopen return
```

The [browser tests](../tests/e2e/specs/gameplay-flow.spec.ts) reload actual
2D and 3D games, restore a second property, simulate full storage and verify
that cancelling a new game keeps both saved copies intact. They also damage one and then both
copies, and check that an older tab cannot replace another tab's purchase
through either **New game** or **Save now**. The Marina case resumes Ant
partway through a repair, checks the cabinet and company costs, then reloads
the same morning a second time to check for a duplicate bill.

## What to measure next

A future experiment could compare autosave alone with autosave plus one
earned job. Assign each company once at first closing. Among all first-day
finishers in each group, measure how many reopen the same company and start a
shift on the next real day and again on day seven. Track the windows separately.
Playing another in-game day in the same session does not count. Monitor restore
failures, skipped offers and immediate continuations. If players reopen but
fail to start, examine the resume flow first. This release adds no experiment
assignment or return tracking.
