# Automatic charging panels and lockout/tagout

**Implemented simulation · eight properties**

The [equipment schedule](../crates/kwt-engine/src/dispatch/panel.rs) supplies the main, row feeders and a dedicated branch for each cabinet. Buying a charger includes its switchgear. Players choose charging equipment, transformer capacity and when to interrupt customers for repairs. The game adds no breaker picker, extra invoice or wiring step.

This is a simplified model for play. The ratings are fictional. Real installations require the local code, equipment listings and manufacturer limits, conductor and termination ratings, fault-current and interrupting ratings, protection coordination, grounding, clearances and site-specific engineering. The service animation is unsuitable for field instruction.

## Equipment the game supplies

The US road-charging reference is the 2023 NEC, an edition [adopted in Phoenix](https://www.phoenix.gov/content/dam/phoenix/pddsite/documents/trt/external/dsd_trt_pdf_00550.pdf). The model assumes continuous duty and a lockable disconnect marked at the charger. It uses a 125% margin on maximum continuous AC input for ordinary branch protection. A lower simultaneous feeder load relies on enforced power management. Dedicated ground-fault markings represent installed protection. The simulation does not calculate actual leakage currents, trip curves or protective-device coordination. See [NFPA Article 625 text, §§625.22 and 625.40–43](https://docinfofiles.nfpa.org/files/AboutTheCodes/70/70_A2025_NEC_P12_FD_MeetingAgenda_0124.pdf#page=113) and [DOE fleet guidance](https://www.energy.gov/cmei/femp/articles/electric-vehicle-supply-equipment-infrastructure-federal-fleet-training).

### Branch schedule

These are **fictional equipment nameplates** for the [build catalog](../crates/kwt-engine/src/grid.rs). A pair of leads sharing one cabinet gets one supply. J1772, CCS1, NACS, mixed leads, wear and cosmetic options leave that supply unchanged.

| Cabinet | AC supply | Max input | 125% | Automatic breaker | Visual |
| --- | --- | ---: | ---: | ---: | --- |
| Level 2, 11.5 kW class | 240 V single-phase | 48 A | 60 A | 60 A, 2 poles | Narrow common handle |
| DC 50 kW | 480 V three-phase | 72 A | 90 A | 90 A, 3 poles | Compact moulded case |
| DC 100 kW | 480 V three-phase | 138 A | 172.5 A | 175 A, 3 poles | Moulded case |
| DC 150 kW | 480 V three-phase | 207 A | 258.75 A | 300 A, 3 poles | Medium case |
| DC 350 kW | 480 V three-phase | 462 A | 577.5 A | 600 A, 3 poles | Large case with trip unit |
| MCS 1 MW | 480 V three-phase | 1,320 A | 1,650 A | 2,000 A, 3 poles | Dedicated switchgear cell |

For DC, estimate maximum input amps from rated output watts divided by `√3 × 480 × efficiency × power factor`. Round input up to the stated design allowance, then choose a supported rating from [Table 240.6(A)](https://docinfofiles.nfpa.org/files/AboutTheCodes/70/70_A2025_NEC_P10_SD_PCSubmittals.pdf#page=294). Use the [installed tiers](../src/systems/scene.rs) and [game coefficients](../crates/kwt-engine/src/charger.rs) of 88%, 92%, 92%, 96%, 96% and 0.95 power factor. Real product input limits and permitted protection take precedence, as illustrated by [ChargePoint's equipment tables](https://docs.chargepoint.com/cpdocs-sec/content/3-dc/express/express-block/sdg-na/05-electrical-design-pb2-sdg-na.htm).

**Level 2** uses a [48 A AC pass-through model](https://energylibrary.tesla.com/docs/Public/Charging/WallConnector/Gen3/Install/UniversalWC/en-us/GUID-5CC6694C-47C9-4515-A156-A5B21EB81C88.html). Its limit is 11.52 kVA at 240 V or 10.56 kVA at 220 V. Onboard conversion is outside the station meter. Direct Level 2 remains available from the property’s built-in supply.

### Property schedule

The charging lineup reserves the [map contract](../assets/maps/). Its main ratings assume balanced three-phase service, no other loads on this lineup, and a hard managed ceiling. Use `1.25 × contract VA ÷ (√3 × line voltage)` as a **game design target** and round up. A larger frame gives no extra utility capacity. The main disconnect covers charging only.

| Property | Bays by row | Map kVA | Assumed bus | Design minimum | Main / minimum bus | Representative installation |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| First Street Station | 4 + 4 | 1,500 | 480 V | 2,255.3 A | 2,500 A | Four 50 kW cabinets and four Level 2 units |
| QuickCharge Express | 2 | 500 | 480 V | 751.8 A | 800 A | 350 + 50 kW fit at 444 kVA. Two 350s share power |
| Central Fleet Plaza | 4 × 6 | 3,000 | 480 V | 4,510.5 A | 5,000 A | 24 × 150 kW request 4,130 kVA |
| Scooter Alley | 4 × 9 | 800 | 380 V | 1,519.3 A | 1,600 A | 36 × 48 A at 220 V request 380 kVA |
| Breakwater Marina | 3 × 4 | 1,200 | 480 V | 1,804.2 A | 2,000 A | Six 100 kW slip chargers and six 150 kW RV chargers request 1,721 kVA |
| Dirtworks Depot | 4 + 2 | 2,500 | 480 V | 3,758.8 A | 4,000 A | Six MCS cabinets request 6,585 kVA. Two fit at full input together |
| Frostpeak Resort | 4 + 4 + 2 | 800 | 480 V | 1,202.8 A | 1,600 A | Six car bays and four trail chargers share one import limit |
| Canal Street | 2 + 2 | 100 | 480 V | 150.4 A | 175 A | Two Level 2 posts per curb. Rows follow charger numbers |

Examples use simultaneous nameplate input before any transformer constraint or vehicle taper. At Dirtworks, two MCS units plus four 50 kW units fit at 2,434 kVA with a 2,500 kVA transformer. Replace those four with 150 kW units and the total rises to 2,883 kVA. Customers share power automatically. The two MCS breakers stay the same.

The main is fixed. Each row uses its heaviest phase up to the managed service limit. A four-bay row of 72 A DC inputs totals 288 A per phase and receives a 400 A breaker. A single strip needs no duplicate row switch. Each bus accommodates its own protective device and largest outgoing frame, with [switchgear compartments](https://www.eaton.com/content/dam/eaton/products/design-guides---consultant-audience/eaton-front-access-low-voltage-switchgear-design-guide-dg019002en.pdf) for large circuits. The model assumes separate secondary sections where required.

[Power dispatch](../crates/kwt-engine/src/dispatch/limits.rs) balances pedestal inputs across phases and divides balanced DC input equally between phases. It reserves gross AC input on each physical path before accounting for upstream solar and storage. Customers take priority over a service pulse. Power density can recover unused capacity within those limits. Without a transformer the DC bank supplies zero. The power view reports the binding limit. Sustained high transformer utilization still builds heat.

**Regional scope.** At Scooter Alley use [EVN's 220/380 V convention](https://evn.com.vn/d6/news/Dich-vu-cap-dien-moi-tu-luoi-dien-ha-ap-220380V--9-174-24681.aspx), 48 A at 220 V (10.56 kVA) with a 63 A phase-and-neutral protective unit, and a separate 480 V secondary for imported DC cabinets. At Breakwater distinguish shore and pier circuits and show ground-fault protection on affected feeders and branches. Review [Vietnam's TCVN 7447-7-722](https://tcvn.gov.vn/quyet-dinh-so-1323-qd-bkhcn-cong-bo-tieu-chuan-quoc-gia/21/07/2023/) and [Ontario's Section 78 amendments](https://esasafe.com/assets/files/esasafe/pdf/amendments/2024/2024-Ontario-Amendments-Final.pdf#page=29) separately. The shared design margin is a simulation convention. Neither boats nor off-road quarry equipment get a US road-EV compliance claim.

## Matching graphics and working lockout

The [directory](../crates/kwt-engine/src/dispatch/board.rs) and [3D cabinet](../v2/live/garage/panel.rs) use the installed bay order. The circuit ID, pole count, amps and voltage on a breaker match the disconnect label on its charger. Doors cover unused ways. The lock eye, moving handle, signed tag and pointer all follow the same switch.

The service desk holds every affected charger out of service, rejects remote starts and blocks test load pulses. A changed ticket or installation preserves the original owner's lock and outages. The owner can secure the work area and release the original switch. Restoration preserves pre-existing closures and leaves replacement equipment disabled. A morning handover retains physical work and the signed lock. It requires fresh verification, including on a job parked with an open door.

### What “Test for voltage” represents

[OSHA 1910.333(b)(2)](https://www.osha.gov/laws-regs/regulations/standardnumber/1910/1910.333) distinguishes checking that equipment cannot restart from a qualified person testing relevant exposed parts for voltage, including unintended sources. A breaker position, stopped session, dark screen or tripped device cannot supply that evidence. [Fluke explains the live–dead–live method](https://www.fluke.com/en-us/learn/blog/electrical/absence-of-voltage-testing) and [a portable reference source](https://www.fluke.com/en-au/learn/blog/digital-multimeters/how-to-verify-electrical-test-tool-operation). The game's worker uses this method for both AC and DC measurements.

Test access varies by product. The [ABB Terra 184 manual, §9.3](https://library.e.abb.com/public/fbfb0658f0b749e2a109c9c35cc19825/Terra%20184%20Gen2%20%28BABA-NEVI%29_NA-Operation%20and%20installation%20manual-EN-Rev.004.pdf#page=74) uses specific barrier access points. The [Siemens SICHARGE UC checklist, p. 22](https://cache.industry.siemens.com/dl/files/371/109815371/att_1309049/v1/sicharge_uc_prevetive_maintenance_checklist_en-US_en-US.pdf#page=22) addresses stored energy and the DC rails. The game places the [fixed terminal guard](../v2/bevy/charger/garage/testing.rs) inside the rear electrical compartment on every model. The AC pedestal has three guarded positions. The converter cabinets also have a third phase and two DC sense points. This rear layout is specific to the game. Other equipment can have separate supplies and different access, protective equipment, discharge intervals and measurement requirements.

One player action starts the [simulated observation](../src/systems/garage/voltage.rs). The worker checks for restart, opens the rear hatch and uses a separate proving unit and a meter with two leads. The display clears while the probes move. The worker checks the meter against the known source before and after each group. The hatch closes after the probes are withdrawn. During a handover, a hatch already open stays open. The test never moves the front service door or the branch guard.

| Simulated equipment | Cabinet observations | Reference observations |
| --- | --- | --- |
| Level 2 | L1 and L2, or L and N at Scooter Alley, plus each conductor to protective earth | Two AC |
| Fast charger and MCS | Three AC phase pairs, three phase-to-earth readings, both DC poles together and each to earth | Two AC and two DC |

The DC discharge wait is compressed for play. The clock never establishes isolation on its own. A live feed ends the test on the first measured pair. A restart, output or control-state change invalidates a pending or completed result. The game grants **Verified** only after the last proof, lead withdrawal and return of the hatch to its original position. A deliberate override remains part of the existing incident scenario.

### Reproduce the checks

- [Catalogue tests](../src/systems/garage/board/electrical/tests.rs) exercise all 12 equipment variants at permitted positions. [Dispatch tests](../src/systems/power_dispatch/protection_tests.rs) cover input, phase, transformer, thermal and service-load limits.
- [Lockout tests](../src/systems/garage/tests/isolation.rs) exercise each owner's 123 correct selections and 116 possible switches with a work bay outside their boundary. They also cover a wrong feed combined with a trip, stale hardware, owner recovery, interruption and remote commands.
- Run `cargo v2-check -- garage:: power_dispatch:: save::tests::shifts`. The [live walkthrough](../v2/live/sites_test/panels.rs) runs with `v2/tools/verify-live.sh --quick panels`. Set `KW_PANEL_TOUCH=portrait` or `KW_PANEL_TOUCH=landscape` for phone layouts. It installs 102 chargers across eight full properties and checks all 102 bay switches, 20 occupied row disconnects and eight mains, including real pointer interaction, signatures, interrupted supplies, an incorrect feed and a complete meter sequence at each property.
