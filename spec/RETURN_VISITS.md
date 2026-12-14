# A reason to reopen Kilowatt Tycoon

Design proposal for the main game. Bookings, rewards and challenge rules below
are examples for playtesting. The main game does not yet save a company between
launches.

## First release — keep the company

At closing, save the settled company automatically. Show **Saved on this device**
only after the write succeeds. Players can close the game or carry straight on.
On return, **Continue company** opens the next build phase at their last station.
Time away costs nothing. Keep **New game** available with a clear confirmation
before replacing a save.

Use the same next-day transition as [Continue](../src/states/day_end/interactions.rs).
Prepare the next morning once, including the carbon price and any pending offer.
Restore cash, history, sites, equipment, cable wear, outstanding repairs, energy
storage, upgrades, pricing, reputation, operator and contract history. Rebuild
the scene from stable game IDs. Keep the previous good save if writing fails.
Reloading must never pay a retainer twice, repeat a leaderboard submission or
erase a fleet breach. Tell players which day is recoverable if they leave
mid-shift.

## First experiment — a customer who remembers you

Use one line in the existing [day report](../v2/live/summary.rs) and one
action on return. The same job is available immediately or after a break.

* **A strong morning at First Street.** A cab company asks for a breakfast
  booking. Show how many cars need charging and by when. Size the booking
  against usable plugs, power limits, required energy and expected dwell times.
  Only mention past cab visits if those drivers actually visited.
* **A rough day.** If equipment failures make a booking unrealistic, offer a
  recovery goal instead. Focus the camera on the affected bay and let the
  player dispatch their hero, hire a technician or skip the job.
* **A visible result.** A successful trial earns a taxi stand and a regular
  morning customer. A missed trial shows what went wrong and offers another
  chance. Keep the stand outside vehicle and pedestrian routes.

Reuse the [fleet scheduler](../src/systems/fleet.rs), real arrivals and metered
energy. A deadline counts only cars that received the promised charge by the
cutoff. Keep the [existing contracts](FLEET.md) and their terms intact.

## Second experiment — a weekly competition

Give everyone the same station, weather, demand schedule and starting budget
for three in-game days. At Breakwater Marina, a regatta puts boats and RVs on
one constrained grid connection. Rank by departures served on time, breaking
ties with operating profit. Count each player's best attempt. Keep the weekly
board separate from the cumulative company score. Let players replay past
events for practice without risking their company.

## What to measure

Compare autosave alone with autosave plus one earned job. Assign each company
once at first closing. Among **all** first-day finishers in each group, measure
how many reopen the same company and start a shift on the next real day and
again on day seven. Track each return window independently. Playing another
in-game day in the same session does not count. Monitor restore failures,
skipped offers and how often players carry on immediately. If players reopen
but fail to start, fix the resume flow before adding more jobs.
