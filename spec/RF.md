# Radio coverage and communication faults

The **RF** button in the top bar shows the active station's weakest charger in both map and 3D views. Select it to open **Manage → Operations** and see which charger has the lowest signal-to-interference-plus-noise ratio (SINR). On an empty lot the HUD and Operations sample the centre at cabinet height. Doc's handheld follows his wrist, so it can give a different reading on the same 2.4 GHz network.

## Reading the meter

- The number is received signal power in **dBm**, with 0 dBm equal to 1 mW. A reading of −45 dBm is stronger than −65 dBm. See [Keysight's guide to decibels](https://helpfiles.keysight.com/csg/89600B/Webhelp/Subsystems/gettingstarted/content/concepts_decibels.htm).
- The bars and colour show how far that signal rises above the combined interference and receiver noise. Operations reports both powers in dBm and their difference in **dB**. An interferer can turn the screen red while the digits hold steady.
- Under **Build → Security & RF**, select the $25,000 booster and point at a legal tile. Compare the weakest SINR and the number of chargers above 20 dB before and after placement. The forecast holds current traffic and load fixed. It ranks every charger again because a different bay may become the weakest. The HUD keeps showing live coverage until you buy.
- In a solo portrait, press **C** twice to see the glass. Doc samples every 0.35 real seconds. The operator picker uses a quiet reference link 24 m horizontally from the entrance radio. The pause portrait mirrors the field meter when Doc is on site.

| SINR | Bars | Backlight | Signal fault risk |
| --- | ---: | --- | --- |
| ≤ 0 dB | 0 | Red | High |
| > 0 to 10 dB | 1 | Red | High |
| > 10 to 20 dB | 2 | Amber | Moderate |
| > 20 to 30 dB | 3 | Green | Low |
| > 30 dB | 4 | Green | Low |

These are game thresholds. [Cisco Meraki's wireless design guidance](https://documentation.meraki.com/Wireless/Design_and_Configure/Architecture_and_Best_Practices/Signal-to-Noise_Ratio_%28SNR%29_and_Wireless_Signal_Strength) gives 20 dB as a useful target for data. A real radio's performance also depends on modulation, coding and traffic.

## Link budget

[The RF model](../src/resources/rf.rs) uses three-dimensional distance in metres. [SiteProjection](../src/helpers/projection.rs) converts one tile to 4 m. The entrance and boosters transmit from 5 m above the lot. Charger receivers sit at the centre of their pads at 1.3 m. The handheld uses its actual position and height. Distances below 1 m use the 1 m value to bound the point-source approximation.

For a clear path and unity receiving gain, [ITU-R P.525](https://www.itu.int/rec/R-REC-P.525-5-202411-I/en) gives the free-space loss. The model treats boosters as coordinated access points with ideal backhaul. It assumes +12 dBm effective isotropic radiated power (EIRP) at the entrance and +16 dBm per booster.

```text
λ = 299792458 m/s / 2.4 GHz
loss_dB(d) = 20 log10(4πd / λ)
signal_dBm = max over radios (EIRP_dBm − loss_dB(d) − roof_loss_dB)
```

The [obstruction model](../src/resources/rf/path.rs) clips each path against the [same footprints and 4.255 m roof deck used in 3D](../src/helpers/amenity.rs). Even the quiet rest lounge casts a radio shadow. Each roof crossing uses two edges, following the diffraction parameter and single-edge loss in [ITU-R P.526, equations 26 and 31 and the flat-roof discussion in §4.3](https://www.itu.int/dms_pubrec/itu-r/rec/p/R-REC-P.526-16-202511-I%21%21PDF-E.pdf#page=20).

For each edge, let h be its height above the straight ray, and a and b the horizontal distances in metres to the two ends of that path. The game floors those distances at 1 m.

```text
v = h √((2/λ) × (1/a + 1/b))
J(v) = 0 for v ≤ −0.78
J(v) = 6.9 + 20 log10(√((v − 0.1)² + 1) + v − 0.1) otherwise
```

The game selects the edge with greater v, then evaluates the other edge against the path to the selected edge. It adds those losses in dB and uses the largest single building loss on each path. That last step is a gameplay approximation for overlapping shadows. Only complete outdoor crossings count. Sources inside a building already include their own enclosure in their assumed emission level. Interference follows the same roof model as wanted signals. Operations reports the selected radio's roof loss separately when present.

Receiver noise uses a 20 MHz bandwidth and a 7 dB noise figure referenced to 290 K. The antenna temperature follows site temperature, including the site's climate offset. The receiver's equivalent noise temperature stays fixed. See [Analog Devices on noise figure and thermal noise](https://www.analog.com/en/resources/technical-articles/noise-figure-measurement-methods-and-formulas--maxim-integrated.html).

```text
T_receiver = 290 K × (10^(7/10) − 1)
N_mW = 1000 × k_B × (T_ambient + T_receiver) × 20000000 Hz
P_mW(x_dBm) = 10^(x_dBm/10)
noise_dBm = 10 log10(N_mW + background_mW + Σ (interferer_mW_at_1m × 10^(−roof_loss_dB/10) / d²))
SINR_dB = signal_dBm − noise_dBm
```

Independent contributions add as linear powers. Doubling their total adds 3.010 dB. Doubling the unobstructed path length costs 6.021 dB. The receiver alone produces −93.965 dBm at 290 K. Background activity raises the displayed value above that floor.

## What is tuned for play

The following assumed in-band powers give the player local problems to solve. They represent time-averaged channel activity, including busy equipment and nearby radios. A charger drawing 150 kW does **not** imply a known level of radiated 2.4 GHz power.

| Source | Assumption |
| --- | --- |
| Background at receiver | −92 dBm overnight, −89 dBm from 06:00 to 21:00, raised to −86 dBm from 07:00 to 09:00 and 17:00 to 19:00 |
| Operating charger at 1 m | −69 dBm at 150 kW. Scale linear interference power by delivered kW / 150. Zero when idle, disabled, faulted or delivering no power. |
| Vehicle at 1 m | −78 dBm at the vehicle's current map position and 1.3 m height. Exclude departures. |
| Amenity at 1 m | Wi-Fi restrooms −61 dBm, snack lounge −59 dBm, restaurant −57 dBm. Use the footprint centre at 3 m height. Rest lounges are quiet. |

An [Auckland parking study](https://www.mdpi.com/2079-9292/12/22/4672) measured signals from −45 to −92 dBm and found free-space propagation a good fit along one car-park-to-road route. Obstructed routes behaved differently. This game approximates the principal roof edges only. It omits wall penetration, reflections, diffraction around the sides, multipath, antenna patterns, channel contention and receiver sensitivity cutoffs. The field study provides a scale check only.

[Published charger compatibility testing](https://www.mdpi.com/1996-1073/15/1/244) measured conducted disturbances from 150 kHz to 30 MHz. Those results cannot calibrate radiated interference at 2.4 GHz. The game simulates a station data link. It does not infer charging-cable signalling, safety limits or mechanical failures from an RF measurement.

## Gameplay integration

[The charger system](../src/systems/charger.rs) rebuilds the site snapshot after placement and grid synchronization, including before opening. It gathers all local sources before sampling any pad. Power and vehicle locations come from the latest completed simulation step. Newly placed equipment affects coverage immediately. Site offsets cancel in lot coordinates, and sources stay on their owning sites. Snapshots are transient and rebuilt after load.

Each charger uses its own unrounded SINR for communication faults. The game scales the communication portion of its existing fault probability by `clamp(1 − SINR_dB / 30, 0, 1)`. The hardware portion stays independent of reception. The underlying 40% communication and 60% hardware weights, wear, maintenance, tier and canopy rules still apply. Each restaurant multiplies both probabilities by 0.85 and enables staff detection after 60 game seconds.

The existing connector-jam event retains a site-wide balancing factor of 0.5 plus the mean of the bounded communication multipliers, between 0.5 and 1.5. This is a gameplay convention. The radio model predicts received power and SINR only.

[Operations](../src/ui/sidebar/operations_panel.rs) shows the weakest pad's actual readings. [Doc's LCD](../v2/live/operators/meter.rs) uses the same sampler and quality bands. Only the displayed values are rounded.

## Reproducible reference case

Use a 16 × 12 lot at 75 °F and midnight, with the entrance at (0, 6), a receiver at (12, 6), and no other sources. This isolates the charger contribution without a vehicle. The horizontal distance is 48 m and the height difference is 3.7 m. The last row adds a booster at (11, 6), 4 m away horizontally.

| Load | Booster | Signal | Noise + interference | SINR | Meter |
| ---: | --- | ---: | ---: | ---: | --- |
| 0 kW | None | −61.7 dBm | −89.9 dBm | 28.2 dB | Green, 3 bars |
| 50 kW | None | −61.7 dBm | −73.7 dBm | 12.0 dB | Amber, 2 bars |
| 150 kW | None | −61.7 dBm | −69.0 dBm | 7.3 dB | Red, 1 bar |
| 150 kW | Adjacent | −38.8 dBm | −69.0 dBm | 30.2 dB | Green, 4 bars |

A second test holds the load at 150 kW and walks a 1.3 m high receiver from the cabinet towards an existing booster 68 m west. The entrance is another 4 m beyond the mast. The first few metres mostly reduce interference. The largest signal gain comes near the mast.

| Walk from cabinet | Signal | SINR | Meter |
| ---: | ---: | ---: | --- |
| 0 m | −60.7 dBm | 8.2 dB | Red, 1 bar |
| 2 m | −60.5 dBm | 14.4 dB | Amber, 2 bars |
| 4 m | −60.2 dBm | 20.3 dB | Green, 3 bars |
| 68 m | −35.4 dBm | 54.3 dB | Green, 4 bars |

A roof test places a quiet 3 × 3 rest lounge at (7, 5) between the entrance at (0, 6) and a receiver at (14, 6). The simulation predicts 22.3 dB of additional loss. Received power falls from −63.0 to −85.3 dBm with unchanged noise. A booster at (13, 6) restores a clear path. A separate two-charger test checks that the forecast matches the installed booster even when the weakest charger changes.

Run `cargo v2-check resources::rf::tests` for the numerical references, `cargo v2-check rf_sources` for charger and vehicle isolation, and `cargo v2-check wrist_displays` for the handheld. Use `cargo v2-check radio_tracks` for map navigation and site switching, and `v2/tools/verify-live.sh --quick management` for the 3D HUD and placement preview.
