# Northstar 0.5.0

This is the MIT-licensed source of [bevy_northstar 0.5.0](https://crates.io/crates/bevy_northstar/0.5.0). The upstream package enables rendering even with its default features disabled.

We keep the library, README and license. The manifest omits example and benchmark targets. The optional `debug-draw` feature gates the renderer, gizmos, debug plugin and debug components. The game enables it. The engine and host use the same upstream pathfinding, movement, neighbourhood and scheduling code with drawing disabled.

Remove the patch once a compatible upstream release separates debug drawing. Compare the headless route and restore regressions and check the host dependency tree before upgrading.
