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
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.function.Function;

/** Reuse compiled code only. Each company has private memory, globals and WASI state. */
final class Reactor implements AutoCloseable {
    private static final WasmModule MODULE = loadModule();
    // Chicory interprets individual functions that exceed the JVM method size limit.
    private static final Function<Instance, Machine> MACHINE = MachineFactoryCompiler.builder(MODULE)
            .withInterpreterFallback(InterpreterFallback.SILENT).compile();

    // Chicory aborts a guest whose thread is interrupted, which would lose the company. Run guest
    // code on our own threads, which no caller can interrupt. Idle threads exit after a minute.
    private static final ExecutorService GUEST_THREADS = Executors.newCachedThreadPool(task -> {
        var thread = new Thread(null, task, "kwt-company", 0, false);
        thread.setDaemon(true);
        return thread;
    });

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
            instance = await(GUEST_THREADS.submit(() -> {
                var guest = Instance.builder(MODULE)
                        .withMachineFactory(MACHINE)
                        .withImportValues(ImportValues.builder().addFunction(wasi.toHostFunctions()).build())
                        .build();
                guest.export("_initialize").apply();
                return guest;
            }));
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

    private JsonElement invoke(JsonElement request) {
        byte[] input = request.toString().getBytes(StandardCharsets.UTF_8);
        // One request and one response share a guest-owned buffer. Never retain its
        // address across calls, including when another thread wakes this company.
        JsonObject response = run(guest -> {
            int start = (int) guest.export("kwt_input_v1").apply(input.length)[0];
            guest.memory().write(start, input);
            long pair = guest.export("kwt_call_v1").apply()[0];
            String result = guest.memory().readString((int) (pair >>> 32), (int) pair);
            return Json.parse(result).getAsJsonObject();
        });
        if (response.has("Err")) {
            var error = response.get("Err");
            if (error.isJsonObject()) throw new CursorException(Json.CODEC.fromJson(error, CursorError.class));
            throw new IllegalArgumentException(error.getAsString());
        }
        return response.get("Ok");
    }

    /** Run one call to completion, holding this company's lock. */
    synchronized <T> T run(Function<Instance, T> call) {
        var guest = instance;
        if (guest == null) throw new IllegalStateException("Company is closed");
        try {
            return await(GUEST_THREADS.submit(() -> call.apply(guest)));
        } catch (RuntimeException | Error e) {
            // A trap may leave a half-mutated simulation. Restore a new instance.
            close();
            throw e;
        }
    }

    /** Wait through interrupts, then hand the interrupt back to the caller. */
    private static <T> T await(Future<T> result) {
        boolean interrupted = false;
        try {
            while (true) {
                try {
                    return result.get();
                } catch (InterruptedException e) {
                    interrupted = true;
                }
            }
        } catch (ExecutionException e) {
            if (e.getCause() instanceof Error error) throw error;
            // The submitted calls throw no checked exceptions.
            throw (RuntimeException) e.getCause();
        } finally {
            if (interrupted) Thread.currentThread().interrupt();
        }
    }

    @Override
    public synchronized void close() {
        if (instance != null) {
            instance = null;
            wasi.close();
        }
    }
}
