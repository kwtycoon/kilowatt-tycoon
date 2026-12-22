package com.kwtycoon.runtime;

import com.dylibso.chicory.compiler.InterpreterFallback;
import com.dylibso.chicory.compiler.MachineFactoryCompiler;
import com.dylibso.chicory.runtime.ImportValues;
import com.dylibso.chicory.runtime.Instance;
import com.dylibso.chicory.runtime.Machine;
import com.dylibso.chicory.wasi.WasiPreview1;
import com.dylibso.chicory.wasm.Parser;
import com.dylibso.chicory.wasm.WasmModule;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonPrimitive;
import com.kwtycoon.contract.CursorError;
import com.kwtycoon.contract.CursorException;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.util.Objects;
import java.util.function.Function;

/** Reuse compiled code only. Each company has private memory, globals and WASI state. */
final class Reactor implements AutoCloseable {
    private static final WasmModule MODULE = loadModule();
    // Chicory interprets individual functions that exceed the JVM method size limit.
    private static final Function<Instance, Machine> MACHINE = MachineFactoryCompiler.builder(MODULE)
            .withInterpreterFallback(InterpreterFallback.SILENT).compile();

    private final WasiPreview1 wasi = WasiPreview1.builder().build();
    private Instance instance;

    private static WasmModule loadModule() {
        try (var in = Reactor.class.getResourceAsStream("company.wasm")) {
            return Parser.parse(Objects.requireNonNull(in, "Missing company.wasm"));
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    Reactor() {
        try {
            instance = Instance.builder(MODULE)
                    .withMachineFactory(MACHINE)
                    .withImportValues(ImportValues.builder().addFunction(wasi.toHostFunctions()).build())
                    .build();
            instance.export("_initialize").apply();
        } catch (RuntimeException | Error e) {
            wasi.close();
            throw e;
        }
    }

    JsonElement read(String name) {
        return invoke(new JsonPrimitive(name));
    }

    JsonElement call(String name, Object argument) {
        return invoke(Json.tag(name, argument));
    }

    // One request and one response share a guest-owned buffer. Never retain its
    // address across calls, including when another thread wakes this company.
    private synchronized JsonElement invoke(JsonElement request) {
        if (instance == null) throw new IllegalStateException("Company is closed");
        byte[] input = request.toString().getBytes(StandardCharsets.UTF_8);
        JsonObject response;
        try {
            int start = (int) instance.export("kwt_input_v1").apply(input.length)[0];
            instance.memory().write(start, input);
            long pair = instance.export("kwt_call_v1").apply()[0];
            String result = instance.memory().readString((int) (pair >>> 32), (int) pair);
            response = Json.parse(result).getAsJsonObject();
        } catch (RuntimeException | Error e) {
            // A trap may leave a half-mutated simulation. Restore a new instance.
            close();
            throw e;
        }
        if (response.has("Err")) {
            var error = response.get("Err");
            if (error.isJsonObject()) throw new CursorException(Json.CODEC.fromJson(error, CursorError.class));
            throw new IllegalArgumentException(error.getAsString());
        }
        return response.get("Ok");
    }

    @Override
    public synchronized void close() {
        if (instance != null) {
            instance = null;
            wasi.close();
        }
    }
}
