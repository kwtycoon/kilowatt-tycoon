using Workerd = import "/workerd/workerd.capnp";
const test :Workerd.Config = (
  services = [
    (name = "probe", worker = (
      compatibilityDate = "2026-01-01",
      modules = [
        (name = "probe.mjs", esModule = embed "probe.mjs"),
        (name = "index.mjs", esModule = embed "node_modules/@kwt/host/index.mjs"),
        (name = "contract.mjs", esModule = embed "node_modules/@kwt/host/contract.mjs"),
        (name = "sdk.mjs", esModule = embed "node_modules/@kwt/host/sdk.mjs"),
        (name = "encode.mjs", esModule = embed "node_modules/@kwt/host/encode.mjs"),
        (name = "kwt_host.js", esModule = embed "node_modules/@kwt/host/kwt_host.js"),
        (name = "host.wasm", wasm = embed "node_modules/@kwt/host/kwt_host_bg.wasm")
      ],
      globalOutbound = "offline"
    )),
    (name = "offline", network = (allow = []))
  ],
  sockets = [(name = "http", http = (), service = "probe")]
);
