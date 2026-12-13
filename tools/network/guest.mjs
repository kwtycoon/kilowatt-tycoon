// Only this test runner reads the built module and glue. The guest gets
// Worker globals without a DOM, module loader, filesystem, fetch or timers.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { runInNewContext } from "node:vm";

export function loadGuest(dir, name = "wasm_network", binding = "Trial") {
    const glue = readFileSync(join(dir, name + ".js"), "utf8");
    const bytes = readFileSync(join(dir, name + "_bg.wasm"));
    const module = new WebAssembly.Module(bytes);
    function freshGuest(compiled = module) {
        return runInNewContext(`
            globalThis.self = globalThis;
            ${glue}
            wasm_bindgen.initSync({ module });
            wasm_bindgen[${JSON.stringify(binding)}];
        `, { module: compiled, WebAssembly, TextDecoder, TextEncoder, crypto, performance });
    }
    return { bytes, freshGuest };
}
