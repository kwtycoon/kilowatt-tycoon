# Keep the public game and the private host runtime independently deployable.
.PHONY: web web-dev web-game web-host verify-release
web: web-host web-game
	node tools/network/release.mjs pair "$${CARGO_TARGET_DIR:-target}"

web-dev:
	KWT_WEB_PREVIEW=1 NO_COLOR=true trunk serve --locked

web-game:
	sh tools/package_game.sh

web-host:
	sh tools/network/build-host.sh

verify-release:
	sh tools/network/verify-release.sh
