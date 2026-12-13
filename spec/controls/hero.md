# Hero, movement and parts cart

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

There is one stationed hero per site. One network controller directs all of them. Each observer can inspect any visible hero, pick a camera and review a quote. The existing [order resolver](../../v2/live/host/orders.rs) decides what H means. The [company](../../crates/kwt-company/src/company/hero.rs) must validate that same decision again when it executes.

## Character and assignment

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Ant | Setup | Write | Partial | NET-008 | Operator selection belongs to company creation. The connected host assigns the site operator and applies Efficiency Freak to repair time. | Crew.Ant, Skill.EfficiencyFreak |
| Mallard | Setup | Write | Partial | NET-008 | Operator selection belongs to company creation. The assigned Customer Magnet perk increases ordinary demand. Timed scenario visits keep their scripted arrivals. | Crew.Mallard, Skill.CustomerMagnet |
| Raccoon | Setup | Write | Partial | NET-008 | Operator selection belongs to company creation. The assigned Utility Insider perk reduces the site’s demand charge. | Crew.Raccoon, Skill.UtilityInsider |
| Open Hero orders | Hero | Local | View | Required | Choose a destination or a unit. The selection tool and highlights stay with this tab. Pressing Hero alone should not move a character. | [Ui.HeroButton](../../v2/live/host.rs), Camera.Hero, Hero.Move, Aim.Tool, [Fn.order](../../v2/live/host/orders.rs) |
| Cancel targeting | Hero | Local | View | Required | Escape dismisses the targeting tool. It must never cancel someone else’s existing walk or work order. | Hero.Cancel |
| Send to a point | Hero | Write | Routed | Required | Use the map target or Shift shortcut. Convert to site-local coordinates. Refuse an invalid destination, navigate around obstacles and preserve the route on restore. | Aim.Shortcut, Order.Move, Game.Hero, Target.Point |
| Walk from Hero view | Hero | Write | Routed | Required | WASD sets direction relative to the camera. Hold Shift to run where allowed. Send at most one stride per displayed tick. Movement expires after four host ticks without new input, including across restore. | Aim.View, Walk.Keys, Order.Stride |
| Steer or run with pointer | Hero | Write | Routed | Required | Hold the movement gesture or right button to steer. Use screen-relative direction in Hero view. The neutral zone issues no order. A held pointer must not assign the cabinet underneath. | Walk.Pointer, Gesture.Run |
| Stop walking | Hero | Write | Routed | Required | Send Stop only for travel. If the operator has arrived, reject the late request and leave the current work intact. | Hero.Stop, Order.Stop |
| Recall | Hero | Write | Routed | Required | Return the operator to the entrance and stand down the assignment. An explicit Recall can interrupt a repair and make the ticket available for dispatch again. | Hero.Recall, Offer.Recall, Order.Recall |
| Contextual H on a unit | Hero | Read | Routed | Required | Resolve H against the selected cabinet, current incident, actor, spares, cart and cash. An expired offer cannot silently become a different action. | Hero.Unit, Target.Unit, [Fn.caption](../../v2/live/host.rs) |
| Guard a cabinet | Hero | Write | Routed | Required | Walk to a reachable post, then guard. Redirecting removes the old guard. Both tabs should see the same post and facing. | Offer.Guard, Order.Guard, State.Guarding, Pose.Guard |
| Free a jammed plug | Hero | Write | Routed | Required | Approve the current numbered repair for $0. Recheck the incident on arrival. Reject a generic guard order during a jam and refuse a second responder. | Offer.Release |
| Assigned technician | Hero | Read | Routed | Required | When a technician already owns the jam, show the assignment and suppress the competing hero action on the unit and map. | Offer.TechnicianAssigned |
| Repair with the hero | Hero | Write | Routed | Required | Bind approval to incident, target, amount and stock. Recheck at arrival. Show the same repair progress and charge once across restore. | Offer.Repair, Order.Repair, State.Repairing, Pose.Repair |
| Insufficient funds | Hero | Read | Routed | Required | Show the exact parts shortfall and leave the repair unapproved. Refresh the quote when cash or coverage changes. | Offer.Short, State.NeedsFunds |
| Work in Garage with the hero | Service | Write | Gap | NET-008 | For eligible hands-on work, enter the normal service view with the chosen job. Connected mode currently bypasses this offer. | Offer.Garage |
| Help another actor | Hero | Write | Routed | Required | The assistance button and H resolve the trapped driver and cabinet on this site. Send a free release for the current incident. Observers can Watch. | Hero.Help |
| Intercept an active threat | Hero | Write | Gap | NET-010 | Send the hero to the affected unit from the tracked incident. Recheck that the same intruder is still active and co-ordinate deterrence. | Hero.Intercept, [Ui.SendHero](../../v2/live/observe/incident.rs), [Fn.Cue.sync](../../v2/live/observe/incident.rs) |
| Idle, waiting and preparation | Hero | Read | Routed | Required | Report the confirmed assignment, including waits for a technician, parts or another job. Recompute the available actions when work changes. | State.Idle, State.Waiting, State.Preparing, Pose.Idle, Pose.Observe, Post.Work, Post.Guard, Post.Observe |
| Walking, running and hauling | Hero | Read | View | Required | Interpolate confirmed pose and travel distance. A camera frame never completes work or consumes a spare. | Pose.Walk, Pose.Run, Pose.Push, Travel.Garage, Travel.Lot |

## Cart and stock

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Select the parts cart | Cart | Local | View | Required | Inspect its stop, contents and reachable drop targets. Keep selection, drag and suggested destination in this tab. | Carry.Select, CartPin.Cart, CartPin.Locker |
| Hold or drag to destination | Cart | Write | Routed | Required | Release at a bay to park or at the locker to restock. A miss sends no order. Preserve the destination, spares and one field repair charge across restore. | Carry.Hold, Carry.Drop, Gesture.Cart, Target.Park |
| Bring the cart | Cart | Write | Routed | Required | Send the site’s hero to collect the cart, then park it by this pad. Validate stock and route again if the lot changes. | Offer.BringCart, Order.Cart |
| Restock at the locker, R | Cart | Write | Routed | Required | Click the locker, use R or the contextual offer. Refill missing stock at arrival. Refuse a redundant restock when full. | Offer.Restock, Order.Restock, Target.Locker |
| Spare cable | Cart | Read | Routed | Required | Use one spare for a damaged lead. Preserve the selected head’s replacement revision and the other lead’s condition across handoff and restore. | Part.Cable |
| Repair kit | Cart | Read | Routed | Required | Debit the appropriate kit and repair cost once on completion. A jam release consumes no kit. | Part.Kit |
| Spare module | Cart | Read | Gap | NET-008 | Keep module stock and service step together. The connected hands-on rack job is missing. | Part.Module |
| Spare filter | Cart | Read | Gap | NET-008 | Distinguish cleaning from replacement. Reserve and spend a replacement only for the corresponding job. | Part.Filter |

## Cart position

| Control | Object | Access | Today | Release | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- | --- |
| Locate the cart and its stops | Cart | Read | Routed | Required | Use the station’s recorded entrance, locker, parked point or bay. Project the destination, current stop and stock through handoff and restore. | Stop.Entrance, Stop.Locker, Stop.Bay, Stop.Parked |
