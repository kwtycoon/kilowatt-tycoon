# Hero, movement and parts cart

[Inventory](README.md) · [Object rules](objects.md) · [Code references](sources.md)

There is one stationed hero per site. One network controller directs all of them. Each observer can inspect any visible hero, pick a camera and review a quote. The existing [order resolver](../../v2/live/host/orders.rs) decides what H means. The [company](../../crates/kwt-company/src/company/hero.rs) must validate that same decision again when it executes.

## Character and assignment

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Ant | Setup | Write | Partial | Efficiency Freak advertises 30% less downtime. Host currently assigns by site ID. Save the chosen character and apply the perk on that site. | Crew.Ant, Skill.EfficiencyFreak |
| Mallard | Setup | Write | Partial | Customer Magnet advertises 20% more walk-ins. Explore uses Mallard. The scripted network arrival stream does not consume this perk. | Crew.Mallard, Skill.CustomerMagnet |
| Raccoon | Setup | Write | Partial | Utility Insider advertises 15% lower demand charges. Apply the site’s confirmed perk at billing. Headless billing currently uses a fixed multiplier. | Crew.Raccoon, Skill.UtilityInsider |
| Open Hero orders | Hero | Local | View | Choose a destination or a unit. The selection tool and highlights stay with this tab. Pressing Hero alone should not move a character. | [Ui.HeroButton](../../v2/live/host.rs), Camera.Hero, Hero.Move, Aim.Tool, [Fn.order](../../v2/live/host/orders.rs) |
| Cancel targeting | Hero | Local | View | Escape dismisses the targeting tool. It must never cancel someone else’s existing walk or work order. | Hero.Cancel |
| Send to a point | Hero | Write | Routed | Use the map target or Shift shortcut. Convert to site-local coordinates. Refuse an invalid destination, navigate around obstacles and preserve the route on restore. | Aim.Shortcut, Order.Move, Game.Hero, Target.Point |
| Walk from Hero view | Hero | Write | Partial | WASD sets direction relative to the camera. Hold Shift to run where allowed. Bound movement on loss of input or control and test at different snapshot rates. | Aim.View, Walk.Keys, Order.Stride |
| Steer or run with pointer | Hero | Write | Partial | Hold the movement gesture or right button to steer. Use screen-relative direction in Hero view. A held pointer must not assign the cabinet underneath. | Walk.Pointer, Gesture.Run |
| Stop walking | Hero | Write | Partial | Stop the current trip only. Confirm the trip is still active when executed. A late stop cannot become a recall or cancel a repair. | Hero.Stop, Order.Stop |
| Recall | Hero | Write | Partial | Explicitly return the hero to the entrance or stand down the current assignment. The present UI also encodes recall as a point destination. Distinguish it from a late stop. | Hero.Recall, Offer.Recall, Order.Recall |
| Contextual H on a unit | Hero | Read | Partial | Recompute the offered verb for this hero, selected cabinet, current job, fault, spare, cart and available money. Never turn an old offer into a different action. | Hero.Unit, Target.Unit, [Fn.caption](../../v2/live/host.rs) |
| Guard a cabinet | Hero | Write | Routed | Walk to a reachable post, then guard. Redirecting removes the old guard. Both tabs should see the same post and facing. | Offer.Guard, Order.Guard, State.Guarding, Pose.Guard |
| Free a jammed plug | Hero | Write | Partial | Use the eligible on-site helper for the same trapped attempt. Guarding a new occupant must not inherit an earlier release. | Offer.Release |
| Repair with the hero | Hero | Write | Routed | Bind approval to incident, target, amount and stock. Recheck at arrival. Show the same repair progress and charge once across restore. | Offer.Repair, Order.Repair, State.Repairing, Pose.Repair |
| Insufficient funds | Hero | Read | Partial | Show the exact parts shortfall and leave the job unapproved. Refresh the offer on cash or coverage changes. | Offer.Short, State.NeedsFunds |
| Work in Garage with the hero | Service | Write | Gap | For eligible hands-on work, enter the normal service view with the chosen job. Connected mode currently bypasses this offer. | Offer.Garage |
| Help another actor | Hero | Write | Partial | Resolve the subject and its current charger before sending the hero. A local entity ID cannot identify a subject after a site switch. | Hero.Help |
| Intercept an active threat | Hero | Write | Gap | Send the hero to the affected unit from the tracked incident. Recheck that the same intruder is still active and co-ordinate deterrence. | Hero.Intercept, [Ui.SendHero](../../v2/live/observe/incident.rs), [Fn.Cue.sync](../../v2/live/observe/incident.rs) |
| Idle, waiting and preparation | Hero | Read | Partial | Display the confirmed assignment and any wait for a technician, parts or another job. Recompute available actions as work changes. | State.Idle, State.Waiting, State.Preparing, Pose.Idle, Pose.Observe, Post.Work, Post.Guard, Post.Observe |
| Walking, running and hauling | Hero | Read | View | Interpolate confirmed pose and travel distance. A camera frame never completes work or consumes a spare. | Pose.Walk, Pose.Run, Pose.Push, Travel.Garage, Travel.Lot |

## Cart and stock

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Select the parts cart | Cart | Local | View | Inspect its stop, contents and reachable drop targets. Keep selection, drag and suggested destination in this tab. | Carry.Select, CartPin.Cart, CartPin.Locker |
| Hold or drag to destination | Cart | Write | Partial | Confirm a valid bay or parts locker on release. A miss must not issue an order or accidentally select a unit behind it. | Carry.Hold, Carry.Drop, Gesture.Cart, Target.Park |
| Bring the cart | Cart | Write | Routed | Send the site’s hero to collect the cart, then park it by this pad. Validate stock and route again if the lot changes. | Offer.BringCart, Order.Cart |
| Restock at the locker, R | Cart | Write | Routed | Click the locker, use R or the contextual offer. Refill missing stock at arrival. Refuse a redundant restock when full. | Offer.Restock, Order.Restock, Target.Locker |
| Spare cable | Cart | Read | Partial | Needed for cable damage or theft. Preserve the selected head, inventory and installed replacement across handoff. | Part.Cable |
| Repair kit | Cart | Read | Partial | Physical faults other than cable damage and theft may require a kit. A simple jam release should not consume one. | Part.Kit |
| Spare module | Cart | Read | Gap | Keep module stock and service step together. The connected hands-on rack job is missing. | Part.Module |
| Spare filter | Cart | Read | Gap | Distinguish cleaning from replacement. Reserve and spend a replacement only for the corresponding job. | Part.Filter |

## Cart position

| Control | Object | Access | Today | Context and expected outcome | Source |
| --- | --- | --- | --- | --- | --- |
| Locate the cart and its stops | Cart | Read | Partial | Resolve entrance, locker, parked point or the actual bay from the site's cart. A new controller should see the same stop, trip and inventory. | Stop.Entrance, Stop.Locker, Stop.Bay, Stop.Parked |
