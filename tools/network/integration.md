# Kilowatt Tycoon web integration build

This directory contains a matched game, host SDK and release manifest. On your own site, serve only the unpacked game, never this directory.

## Start a local company

Use Node.js 22.12 or later, npm and tar. From a fresh directory containing the unzipped artifact, run these commands. On macOS use `shasum -a 256 -c SHA256SUMS` for the first step.

```sh
sha256sum -c SHA256SUMS
mkdir game
tar -xzf kwt-game-web.tar.gz -C game
npm install --prefix . --offline --ignore-scripts --no-fund --no-audit ./kwt-host.tar.gz
node node_modules/@kwt/host/examples/serve.mjs ./game
```

Open the printed `?network` URL in two tabs. Change the energy price in **Manage → Pricing** in the first tab and check the second tab for the new price. The second tab starts as an observer. Stop the server with Ctrl+C. Restarting it creates a fresh in-memory company.

## Embed the host

Install `kwt-host.tar.gz` in your application. The package includes the WebAssembly engine, the JavaScript and TypeScript APIs, the contract schema and runnable examples. See `node_modules/@kwt/host/EMBEDDING.md` for the SDK and `node_modules/@kwt/host/README.md` for OCPP and OCPI. The `@kwt/host/serve` entry point attaches the game to a Node host.

Keep `kwt-web-release.json` with the two archives. It records interface and checkpoint versions, layout revisions, archive sizes and SHA-256 digests. Keep credentials, private host files and saved companies outside the game directory.
