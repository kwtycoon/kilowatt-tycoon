using Workerd = import "/workerd/workerd.capnp";
const test :Workerd.Config = (
  services = [
    (name = "probe", worker = (
      compatibilityDate = "2026-01-01",
      modules = [
        (name = "probe.mjs", esModule = embed "probe.mjs"),
        (name = "host.js", esModule = embed "node_modules/@kwt/host/kwt_host.js"),
        (name = "host.wasm", wasm = embed "node_modules/@kwt/host/kwt_host_bg.wasm")
      ],
      globalOutbound = "offline"
    )),
    (name = "offline", network = (allow = []))
  ],
  sockets = [(name = "http", http = (), service = "probe")]
);
