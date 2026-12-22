package com.kwtycoon.runtime;

import static com.kwtycoon.contract.Contract.TICK_HZ;
import static org.junit.jupiter.api.Assertions.*;

import com.kwtycoon.contract.*;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.Test;

class ReactorTest {
    private static Company demo() {
        return Company.builder().site(new SiteConfig(23, Layout.EXPRESS)
                .withTrafficProfile(TrafficProfile.ACCELERATED)).build();
    }

    @Test
    void anInterruptedCallerGetsItsAnswerAndKeepsItsInterrupt() throws Exception {
        try {
            Thread.currentThread().interrupt();
            try (var company = demo()) {
                assertTrue(Thread.currentThread().isInterrupted());
                assertEquals(1, company.step(1).tick());
                assertTrue(Thread.currentThread().isInterrupted());
                assertEquals(1, CompletableFuture.supplyAsync(() -> company.clock().tick())
                        .orTimeout(10, TimeUnit.SECONDS).handle((tick, error) -> {
                            assertNull(error);
                            return tick;
                        }).join());
            }
        } finally {
            Thread.interrupted();
        }
    }

    @Test
    void interruptsDuringACallLeaveTheCompanyRunning() throws Exception {
        try (var company = demo()) {
            var started = new CountDownLatch(1);
            var result = new CompletableFuture<Integer>();
            int steps = 200;
            var caller = new Thread(() -> {
                try {
                    started.countDown();
                    int interrupted = 0;
                    for (int i = 0; i < steps; i++) {
                        company.step(TICK_HZ);
                        // Enter the next call uninterrupted, so an interrupt lands inside it.
                        if (Thread.interrupted()) interrupted++;
                    }
                    result.complete(interrupted);
                } catch (Throwable e) {
                    result.completeExceptionally(e);
                }
            });
            caller.start();
            started.await();
            while (caller.isAlive()) {
                caller.interrupt();
                caller.join(1);
            }
            assertTrue(result.get(0, TimeUnit.SECONDS) > 0);
            assertEquals(steps * TICK_HZ, company.clock().tick());
        }
    }

    @Test
    void aGuestTrapStillClosesTheCompany() {
        try (var reactor = new Reactor()) {
            // An allocation of the whole address space traps in the guest.
            assertThrows(RuntimeException.class, () -> reactor.run(guest -> guest.export("kwt_input_v1").apply(-1)));
            var closed = assertThrows(IllegalStateException.class, () -> reactor.read("fault_catalog"));
            assertEquals("Company is closed", closed.getMessage());
        }
    }
}
