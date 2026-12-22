package com.kwtycoon.runtime;

import static com.kwtycoon.contract.CommandStatus.*;
import static com.kwtycoon.contract.Contract.TICK_HZ;
import static org.junit.jupiter.api.Assertions.*;

import com.kwtycoon.contract.*;
import java.time.Instant;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import org.junit.jupiter.api.Test;

class CompanyTest {
    private static final Instant EPOCH = Instant.parse("2027-01-01T08:00:00Z");

    private static Company.Builder demo() {
        return Company.builder().networkId("dépôt")
                .site(new SiteConfig(23, Layout.EXPRESS).withTrafficProfile(TrafficProfile.ACCELERATED));
    }

    @Test
    void physicalCommandsAndReplayUseStableInstallationIds() {
        try (var company = demo().site(41, Layout.FIRST_STREET).build()) {
            Simulator network = company;
            assertEquals("dépôt", network.networkId());
            var initial = network.eventsSince(0);
            assertEquals(network.networkId(), initial.networkId());
            assertEquals(network.equipment().size(), initial.events().size());
            assertTrue(initial.events().stream().allMatch(e -> e.event() instanceof Transition.ChargerInstalled));
            var cabinet = network.equipment().get(0);
            assertEquals(new ChargerId(23, 1), cabinet.id());
            assertEquals(new Pad(2, 1), cabinet.pad());
            assertEquals(ConnectorStandard.CCS1, cabinet.connectors().get(0).standard());
            assertEquals(cabinet.id(), cabinet.connectors().get(0).id().evse().charger());
            assertThrows(UnsupportedOperationException.class, () -> cabinet.connectors().clear());

            var limit = new Operation.Limit(cabinet.id(), 17.25, null);
            assertEquals(APPLIED, network.operate(limit).status());
            assertEquals(APPLIED, network.operate(new Operation.Breaker(cabinet.id(), true)).status());
            var changed = network.eventsSince(initial.through());
            assertEquals(changed, network.eventsSince(initial.through()));
            assertTrue(network.eventsSince(changed.through()).events().isEmpty());
            var transitions = changed.events().stream().map(NetworkEvent::event).toList();
            assertTrue(transitions.contains(new Transition.LimitChanged(cabinet.id(), 17.25, null)));
            assertTrue(transitions.contains(new Transition.BreakerChanged(cabinet.id(), true)));
            assertTrue(transitions.contains(new Transition.ChargerPowerChanged(cabinet.id(), false, null)));
            assertEquals(APPLIED, network.operate(new Operation.MainBreaker(23, true)).status());
            assertTrue(network.eventsSince(changed.through()).events().stream()
                    .allMatch(e -> e.location() == 23));
            var refused = network.operate(new Operation.Breaker(new ChargerId(23, 9999), false));
            assertEquals(REJECTED, refused.status());
            assertNotNull(refused.reason());
            var range = assertThrows(CursorException.class, () -> network.eventsSince(Long.MAX_VALUE)).range();
            assertEquals(new CursorError(Long.MAX_VALUE, 0, network.eventCursor()), range);
            assertThrows(IllegalArgumentException.class,
                    () -> network.operate(new Operation.Limit(cabinet.id(), Double.NaN, null)));
            assertEquals(0, network.clock().tick());
        }
    }

    @Test
    void adaptersAreOptInAndInterruptedConsumersCanDetectAReplayGap() {
        try (var company = Company.builder().site(23, Layout.EIGHT_BAY).build()) {
            assertTrue(company.ocppStations().isEmpty());
            assertTrue(company.ocpi().isEmpty());
            assertTrue(company.openAdr().isEmpty());
            // Generate a guaranteed transition on every write without waiting for traffic.
            long head = company.eventCursor();
            for (int i = 0; i <= Contract.EVENT_HISTORY && head <= Contract.EVENT_HISTORY; i++) {
                var change = company.operate(new Operation.MainBreaker(23, i % 2 == 0));
                assertEquals(APPLIED, change.status());
                head = change.eventCursor();
            }
            assertTrue(head > Contract.EVENT_HISTORY);
            var range = assertThrows(CursorException.class, () -> company.eventsSince(0)).range();
            assertEquals(company.eventCursor() - Contract.EVENT_HISTORY, range.oldestAvailable());
            assertTrue(company.eventsSince(range.current()).events().isEmpty());
        }
    }

    @Test
    void wakeCatchesUpWithoutSkippingOrRewinding() {
        try (var company = demo().at(EPOCH.plusMillis(800))) {
            assertEquals(EPOCH, company.clock().epoch());
            assertEquals(0, company.wake(EPOCH.plusMillis(33)).tick());
            assertEquals(1, company.wake(EPOCH.plusMillis(34)).tick());
            assertEquals(1 + TICK_HZ, company.wake(EPOCH.plusSeconds(2)).tick());
            assertEquals(2 * TICK_HZ, company.wake(EPOCH.plusSeconds(2)).tick());
            assertEquals(2 * TICK_HZ, company.wake(EPOCH).tick());
            assertEquals(2 * TICK_HZ, company.businessReport().tick());
            assertThrows(IllegalArgumentException.class, () -> company.step(-1));
            assertThrows(IllegalArgumentException.class, () -> company.step(TICK_HZ + 1));
        }
    }

    @Test
    void privatePlayerStateAndLostReplySurviveAColdRestore() {
        String checkpoint;
        String transfer;
        PollResponse result;
        try (var company = demo().at(EPOCH)) {
            var players = company.players();
            players.join("a", EPOCH);
            players.join("b", EPOCH);
            var first = players.poll("a", EPOCH, "{}");
            assertTrue(first.control().yours());
            assertNotNull(first.snapshot());
            assertFalse(players.poll("b", EPOCH, "{}").control().yours());
            assertThrows(IllegalArgumentException.class, () -> players.poll("a", EPOCH,
                    "{\"operation\":{\"kind\":\"main_breaker\",\"location\":23,\"open\":true}}"));
            assertThrows(IllegalArgumentException.class, () -> players.poll("a", EPOCH, "{\"operation\":null}"));
            assertThrows(IllegalArgumentException.class, () -> players.poll("a", EPOCH, "{"));
            assertThrows(IllegalArgumentException.class, () -> players.poll("outsider", EPOCH, "{}"));
            var ask = players.poll("b", EPOCH, control(first.control().revision(), "request"));
            assertTrue(ask.control().waiting());
            transfer = control(ask.control().revision(), "handoff");
            result = players.poll("a", EPOCH, transfer);
            assertFalse(result.control().yours());
            assertTrue(players.poll("b", EPOCH, "{}").control().yours());
            company.step(1);
            checkpoint = company.checkpoint();
        }
        try (var restored = Company.restore(checkpoint)) {
            assertEquals("dépôt", restored.networkId());
            assertEquals(1, restored.clock().tick());
            var players = restored.players();
            assertEquals(result.replies(), players.poll("a", EPOCH, transfer).replies());
            assertTrue(players.poll("b", EPOCH, "{}").control().yours());
            players.leave("b");
            assertThrows(IllegalArgumentException.class, () -> players.poll("b", EPOCH, "{}"));
        }
    }

    private static String control(long revision, String action) {
        return """
                {"batch":{"revision":%d,"requests":[{"id":1,"intent":{"control":"%s"}}]}}
                """.formatted(revision, action);
    }

    @Test
    void scheduledInputsAndCheckpointsAreDeterministic() {
        var custom = new TrafficProfile.Custom(new TrafficSettings().withArrivalsPerDay(120.0));
        try (var original = Company.builder().site(new SiteConfig(1, Layout.EDISON)
                .withTrafficProfile(custom).withArrivalsUntil(0L)).build()) {
            var charger = original.equipment().get(0).id();
            assertEquals(APPLIED, original.injectFault(new ScheduledFault(2, charger, FaultType.GROUND_FAULT)).status());
            var driver = original.dispatchDriver(new Arrival(1, 1, "guest"));
            assertEquals(APPLIED, driver.status());
            assertEquals("guest", driver.arrival().arrival().visit());
            assertThrows(IllegalArgumentException.class, original::checkpoint);
            original.step(1);
            try (var copy = Company.restore(original.checkpoint())) {
                original.step(1);
                assertEquals(1, copy.clock().tick());
                assertTrue(copy.activeFaults().isEmpty());
                copy.step(1);
                assertEquals(FaultType.GROUND_FAULT, copy.activeFaults().get(0).fault());
                assertEquals(original.eventsSince(0), copy.eventsSince(0));
                assertEquals(original.businessReport(), copy.businessReport());
            }
        }
    }

    @Test
    void powerCycleReportsThePhysicalTransition() {
        try (var company = demo().build()) {
            var id = company.equipment().get(0).id();
            var before = company.eventsSince(0).through();
            var reset = company.operate(new Operation.PowerCycle(id, ResetMode.IMMEDIATE));
            assertEquals(APPLIED, reset.status());
            assertTrue(company.eventsSince(before).events().stream().map(NetworkEvent::event)
                    .anyMatch(new Transition.ChargerPowerChanged(id, false, ResetMode.IMMEDIATE)::equals));
        }
    }

    @Test
    void malformedInputsAndClosedInstancesFailCleanly() {
        assertThrows(IllegalArgumentException.class, () -> demo().site(23, Layout.EDISON).build());
        assertThrows(IllegalArgumentException.class, () -> Company.restore("{}"));
        var company = demo().live();
        company.close();
        company.close();
        assertThrows(IllegalStateException.class, company::clock);
        assertThrows(IllegalStateException.class, () -> company.players().join("test", EPOCH));
    }

    @Test
    void concurrentHostCallsShareOneBoundedGuestBuffer() throws Exception {
        try (var company = demo().build()) {
            var pool = Executors.newFixedThreadPool(2);
            try {
                var first = pool.submit(() -> company.step(1));
                var second = pool.submit(() -> company.step(1));
                assertEquals(3, first.get(10, TimeUnit.SECONDS).tick() + second.get(10, TimeUnit.SECONDS).tick());
                assertEquals(2, company.clock().tick());
            } finally {
                pool.shutdownNow();
            }
        }
    }
}
