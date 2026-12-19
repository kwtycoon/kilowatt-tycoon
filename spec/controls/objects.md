# Which object owns a control?

[Inventory and status key](README.md) · [Source index](sources.md)

A network has **one controller across all sites**. These objects tell the game which state to display and validate. They never confer a second grant. This table is the proposed policy for both play modes. The catalog records what the current build actually supports.

A **Local** choice changes one person's view or preferences. **Read** needs a visible, authorized object. **Write** needs the current controller plus the object checks below. In solo play the player holds that authority. **Auto** is an outcome produced once by the simulation. **Host** belongs to the embedding service, **Solo** to the local campaign and **Internal** to code with no player command. An object may support more than one kind of action.

| Object | Access | Stable target | What must be true when acting |
| --- | --- | --- | --- |
| View | Local, Read | Tab and selected object | Site belongs to the visible set. Camera, menus, zoom, drafts and tool choice stay in this tab. |
| Preferences | Local | Person or device | Apply sound, music, units, tips and accessibility choices independently of control. |
| Session | Local, Read, Host | Network, connection and grant revision | Host authenticates each connection. A new revision invalidates pending requests and writes. |
| Campaign | Read, Write, Auto, Solo, Host | Company and checkpoint generation | Separate lifecycle from gameplay. A connected menu cannot load a local company over a live world. |
| Clock | Read, Auto, Solo | Network tick, site time and reporting day | Run once per network. Solo owns speed, pausing and day transitions. Viewing a modal never holds the shared clock. |
| Setup | Local, Read, Write, Solo | Company, character and site | Keep the draft local. Confirm the choice once. Rejoining loads the existing hero and progress. |
| Sites | Local, Read, Write | Company, stable site and listing | Inspect and switch freely. Route strategy writes through the individual pricing, power or cost rule. For leases check availability, funds and eligibility, then add the site once for all tabs. |
| Lot | Local, Read, Write | Site, installation revision and cells | Use the same placement, cost, wiring, occupancy and sale checks on preview and commit. Protect active jobs and visits. |
| Upgrades | Local, Read, Write, Auto | Site, upgrade and current tier | Check prerequisites, availability, active interval and cash when buying. Recompute dependent offers immediately. |
| Pricing | Read, Write, Auto | Site, current strategy and tariff period | Check unlock, active mode, override, bounds and current values. Price a metered interval exactly once. |
| Power | Read, Write, Auto | Site, physical grid, policy and active event | Check capability, battery and solar context, mode, override and event expiry. Show measured delivery and energy after dispatch. |
| Costs | Read, Write, Auto | Site, plan, covered assets and period | Validate tier, budget and quote. Reconcile accruals, coverage, claims and company postings. |
| Demand | Read, Write, Auto | Site, demand stream and traffic setting | Changes affect future arrivals. Preserve schedules, customers already on site and random stream on restore. |
| Cabinet | Local, Read, Write, Auto | Site, installation revision and stable charger ID | Resolve the current pad and outlet for that installation. Check state, cooldown, reservations and authority over this operation. |
| Attempt | Read, Write, Auto | Charger, EVSE, fitted head, visit, attempt and optional session | Recheck physical contact, current attempt, admission, withdrawal and ownership. Never charge or settle a successor by mistake. |
| Incident | Local, Read, Write, Auto | Site, subject, incident and order revision | Check the fault or threat still exists. Enforce one assignment and one settlement per job. |
| Hero | Local, Read, Write, Auto | Site and stationed hero | Check current activity, reachable target, funds and any work in progress. Use stable target IDs across tabs. |
| Cart | Local, Read, Write, Auto | Site, cart, stop and inventory | Check current owner, route, available parts, locker and quote. Reserve and consume each part once. |
| Service | Local, Read, Write, Auto | Site, cabinet, service job and work step | Inspect freely. Validate task, current step, power, actor, inventory, time and quote before changing anything. |
| Fleet | Local, Read, Write, Auto | Company, site, offer or obligation | Recheck expiry, capacity, vehicle compatibility and remaining obligation before resolving an offer. |
| Returns | Local, Read, Write, Auto | Site, returning group and visit | Recheck terms, window, reserved capacity, prior response and progress. Preserve the decision on restore. |
| Reports | Local, Read, Auto, Host | Company or site, day, period and record | Read posted facts for the selected scope. Keep paging and selection local. External scores need host approval. |
| Notices | Local, Read, Auto | Audience, stable event ID and subject | Project an event once. Read, dismiss and mute locally. A shortcut inherits the target object's own permission. |
| Awards | Local, Read, Auto | Company and achievement | Evaluate qualifying facts once. Selecting a badge or reopening history cannot award it. |
| Integration | Host, Read, Internal | Network, resource and configured external authority | Keep credentials, routing and external writes in the host. The player's grant cannot override an external authority. |
| Internal | Internal | Code or test fixture | No ordinary player action. Do not expose it just because a Rust enum contains it. |

Use stable business identities for saved data. An ECS entity, visible list offset, pointer coordinate, displayed name or tab's current selection is never sufficient authority. Revisions, expiry and preconditions describe checks needed for parity. Some still require support in the game or host.
