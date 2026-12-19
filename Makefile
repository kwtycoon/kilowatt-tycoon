# Keep the public game and the private host runtime independently deployable.
.PHONY: web web-game web-host
web: web-host web-game
	node tools/network/release.mjs pair "$${CARGO_TARGET_DIR:-target}"

web-game:
	sh tools/package_game.sh

web-host:
	sh tools/network/build-host.sh
