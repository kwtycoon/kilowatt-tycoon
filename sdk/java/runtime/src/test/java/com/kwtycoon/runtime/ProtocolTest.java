package com.kwtycoon.runtime;

import static com.kwtycoon.contract.CommandStatus.*;
import static com.kwtycoon.contract.Contract.TICK_HZ;
import static org.junit.jupiter.api.Assertions.*;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.kwtycoon.contract.*;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

class ProtocolTest {
    private static final String EVENT = """
            [{"objectType":"EVENT","id":"e","programID":"p","targets":["express"],
              "payloadDescriptors":[{"objectType":"EVENT_PAYLOAD_DESCRIPTOR",
                "payloadType":"IMPORT_CAPACITY_LIMIT","units":"W"}],
              "intervalPeriod":{"start":"2026-01-01T00:00:00Z","duration":"PT180S"},
              "intervals":[{"id":0,"payloads":[{"type":"IMPORT_CAPACITY_LIMIT","values":[50000]}]}]}]
            """;

    private static Company create(boolean traffic) {
        return Company.builder().site(new SiteConfig(23, Layout.EXPRESS)
                .withTrafficProfile(TrafficProfile.ACCELERATED).withSupervised(true)
                .withArrivalsUntil(traffic ? 1 : 0)).build();
    }

    private static <T> T only(List<T> items) {
        assertEquals(1, items.size(), items::toString);
        return items.get(0);
    }

    // One round trip per CSMS CALL. Leave inbound commands for the host to review.
    private static List<String> exchange(OcppStation station) {
        var actions = new ArrayList<String>();
        for (int round = 0; round < 50; round++) {
            var outbound = station.takeOutbound();
            if (outbound.isEmpty()) return actions;
            for (var message : outbound) {
                var frame = JsonParser.parseString(message).getAsJsonArray();
                assertEquals(2, frame.get(0).getAsInt());
                var action = frame.get(2).getAsString();
                actions.add(action);
                var result = switch (action) {
                    case "BootNotification" ->
                        "{\"status\":\"Accepted\",\"interval\":300,\"currentTime\":\"2026-01-01T00:00:00Z\"}";
                    case "Authorize" -> station.version() == OcppVersion.V16
                            ? "{\"idTagInfo\":{\"status\":\"Accepted\"}}"
                            : "{\"idTokenInfo\":{\"status\":\"Accepted\"}}";
                    case "StartTransaction" -> "{\"transactionId\":7,\"idTagInfo\":{\"status\":\"Accepted\"}}";
                    case "StopTransaction", "TransactionEvent", "StatusNotification", "MeterValues",
                            "NotifyChargingLimit" -> "{}";
                    default -> throw new AssertionError("Unexpected station call " + message);
                };
                station.receive("[3," + frame.get(1) + "," + result + "]");
            }
        }
        throw new AssertionError("Unbounded exchange");
    }

    @Test
    void bothOcppVersionsRequireAnExplicitDecisionAndObserveRealPower() {
        for (var version : OcppVersion.values()) {
            try (var company = create(false)) {
                var id = company.equipment().get(0).id();
                var station = company.attachOcpp(id, version);
                assertThrows(IllegalArgumentException.class, () -> company.attachOcpp(id, version));
                station.connected();
                assertEquals("BootNotification", exchange(station).get(0));
                assertTrue(station.reachable());
                assertTrue(station.offlineReason().isEmpty());
                var mode = version == OcppVersion.V16 ? "Hard" : "Immediate";
                station.receive("[2,\"first\",\"Reset\",{\"type\":\"" + mode + "\"}]");
                var proposal = only(station.commands());
                assertInstanceOf(Operation.PowerCycle.class, proposal.operation());
                assertEquals(REJECTED, proposal.deny().status());
                assertThrows(IllegalArgumentException.class, proposal::allow);
                assertTrue(only(station.takeOutbound()).contains("\"Rejected\""));
                assertTrue(station.reachable());
                station.receive("[2,\"second\",\"Reset\",{\"type\":\"" + mode + "\"}]");
                assertEquals(APPLIED, only(station.commands()).allow().status());
                assertTrue(only(station.takeOutbound()).contains("\"Accepted\""));
                assertEquals(OfflineReason.RESTARTING, station.offlineReason().orElseThrow());
                station.disconnected();
                company.operate(new Operation.MainBreaker(23, true));
                assertFalse(station.powered());
                assertEquals(OfflineReason.POWER_OFF, station.offlineReason().orElseThrow());
            }
        }
    }

    private static OpenAdrVen register(Company company) {
        var config = new OpenAdrConfig("p", "kwt", Map.of(23L, "express"));
        var ven = company.attachOpenAdr(config);
        assertTrue(ven.venId().isEmpty());
        var registration = only(ven.takeOutbound());
        assertEquals(OpenAdrPath.VENS, registration.path());
        assertEquals("kwt", body(registration.body()).get("venName").getAsString());
        ven.receiveResponse(registration.id(), "{\"id\":\"v1\"}");
        assertEquals("v1", ven.venId().orElseThrow());
        var resource = only(ven.takeOutbound());
        assertEquals(OpenAdrPath.RESOURCES, resource.path());
        assertEquals("express", body(resource.body()).get("resourceName").getAsString());
        ven.receiveResponse(resource.id(), "{\"id\":\"r1\"}");
        assertTrue(ven.eventsQuery(0).contains(new OpenAdrVen.Parameter(OpenAdrQuery.TARGETS, "express")));
        assertTrue(ven.eventsQuery(50).contains(new OpenAdrVen.Parameter(OpenAdrQuery.SKIP, "50")));
        assertThrows(IllegalArgumentException.class, () -> company.attachOpenAdr(config));
        return ven;
    }

    private static JsonObject body(JsonBody value) {
        return JsonParser.parseString(value.json()).getAsJsonObject();
    }

    @Test
    void withdrawnEventsInvalidatePriorApprovalHandles() {
        try (var company = create(false)) {
            var ven = register(company);
            ven.receiveEvents(EVENT);
            var request = only(ven.commands());
            ven.receiveEvents("[]");
            assertThrows(IllegalArgumentException.class, request::allow);
            assertTrue(ven.commands().isEmpty());
            assertFalse(company.eventsSince(0).events().stream()
                    .anyMatch(e -> e.event() instanceof Transition.ImportLimitChanged));
        }
    }

    @Test
    void ocpiPagesUseTheConfiguredNetworkAndTypedFilters() {
        try (var company = Company.builder().site(23, Layout.EXPRESS).site(41, Layout.EDISON).build()) {
            var cpo = company.attachOcpi(new OcpiConfig().withNetworkCode("DEP").withPush(false));
            var query = new OcpiQuery().withLimit(1).withDateFrom(company.clock().epoch());
            var page = cpo.locations(query);
            assertEquals(2, page.total());
            var first = only(page.items());
            assertTrue(first.id().startsWith("DEP-"));
            assertEquals(2, first.evses().size());
            var next = cpo.locations(page.next().orElseThrow());
            assertNotEquals(first.id(), only(next.items()).id());
            assertTrue(next.next().isEmpty());
            assertFalse(cpo.tariffs(new OcpiQuery()).items().isEmpty());
            assertThrows(IllegalArgumentException.class, () -> cpo.locations(query.withLimit(0)));
        }
    }

    @Test
    void authorizedUtilityLimitSurvivesRestoreAndCancelsWithAMeterReport() {
        String checkpoint;
        try (var company = create(false)) {
            var ven = register(company);
            company.step(1);
            ven.receiveEvents(EVENT);
            var request = only(ven.commands());
            assertEquals(new Operation.Import(23, 50.0, 180L * TICK_HZ), request.operation());
            assertThrows(IllegalArgumentException.class, () -> ven.receiveEvents(EVENT.replace("50000", "-20")));
            checkpoint = company.checkpoint();
        }
        try (var company = Company.restore(checkpoint)) {
            var ven = company.openAdr().orElseThrow();
            var request = only(ven.commands());
            assertEquals(APPLIED, request.allow().status());
            assertThrows(IllegalArgumentException.class, request::allow);
            assertTrue(ven.commands().isEmpty());
            var changes = company.eventsSince(0).events().stream().map(NetworkEvent::event).toList();
            assertTrue(changes.contains(new Transition.ImportLimitChanged(ImportSource.UTILITY, 50.0, 180L * TICK_HZ)));
            company.step(TICK_HZ);
            ven.receiveEvents("[]");
            var clear = only(ven.commands());
            assertNull(assertInstanceOf(Operation.Import.class, clear.operation()).kw());
            assertEquals(APPLIED, clear.allow().status());
            var report = only(ven.takeOutbound());
            assertEquals(OpenAdrPath.REPORTS, report.path());
            assertEquals("e", body(report.body()).get("eventID").getAsString());
            ven.retry(report.id());
            assertEquals(report, only(ven.takeOutbound()));
            ven.receiveResponse(report.id(), "{}");
            assertEquals(0, ven.missedReports());
        }
    }

    private static JsonObject first(OcpiCpo cpo, OcpiModule module) {
        var response = cpo.handleRequest(OcpiRequest.get(module));
        assertEquals(200, response.status());
        assertEquals(1000, response.body().statusCode());
        var envelope = JsonParser.parseString(OcpiCpo.responseJson(response)).getAsJsonObject();
        return envelope.getAsJsonArray("data").get(0).getAsJsonObject();
    }

    @Test
    void oneSaleUnderAllThreeProtocolsCanBeStoppedAfterAColdRestart() {
        String checkpoint;
        String session;
        try (var company = create(true)) {
            var station = company.attachOcpp(company.equipment().get(0).id(), OcppVersion.V201);
            var cpo = company.attachOcpi(new OcpiConfig().withPush(false));
            var ven = register(company);
            assertThrows(IllegalArgumentException.class, () -> company.attachOcpi(new OcpiConfig()));
            assertFalse(first(cpo, OcpiModule.LOCATIONS).getAsJsonArray("evses").isEmpty());
            station.connected();
            exchange(station);
            ven.receiveEvents(EVENT);
            assertEquals(APPLIED, only(ven.commands()).allow().status());
            var actions = new ArrayList<String>();
            for (int second = 0; second < 35; second++) {
                company.step(TICK_HZ);
                actions.addAll(exchange(station));
                for (var command : station.commands()) {
                    assertInstanceOf(Operation.Authorize.class, command.operation());
                    assertNotEquals(REJECTED, command.allow().status());
                }
            }
            assertTrue(actions.contains("Authorize"));
            assertTrue(actions.contains("TransactionEvent"));
            var active = only(cpo.sessions(new OcpiQuery()).items());
            session = active.id();
            assertTrue(active.kwh() > 0);
            assertTrue(cpo.meter(session).orElseThrow().energyWh() > 0);
            var request = OcpiRequest.command(OcpiCommand.STOP_SESSION, "stop-1",
                    "{\"session_id\":\"" + session + "\",\"response_url\":\"https://example.invalid/stop\"}");
            var receipt = cpo.handleRequest(request);
            assertEquals("ACCEPTED", body(receipt.body().data()).get("result").getAsString());
            assertInstanceOf(Operation.Stop.class, only(cpo.commands()).operation());
            station.disconnected();
            checkpoint = company.checkpoint();
        }
        try (var company = Company.restore(checkpoint)) {
            var station = only(company.ocppStations());
            assertEquals(OcppVersion.V201, station.version());
            assertEquals(company.equipment().get(0).id(), station.charger());
            assertEquals("v1", company.openAdr().orElseThrow().venId().orElseThrow());
            var cpo = company.ocpi().orElseThrow();
            station.connected();
            exchange(station);
            var stop = only(cpo.commands());
            assertNotEquals(REJECTED, stop.allow().status());
            assertThrows(IllegalArgumentException.class, stop::allow);
            company.step(1);
            assertTrue(exchange(station).contains("TransactionEvent"));
            var callback = only(cpo.takeOutbound());
            assertEquals("https://example.invalid/stop", callback.path());
            assertEquals("ACCEPTED", body(callback.body()).get("result").getAsString());
            assertEquals(callback, only(cpo.inFlight()));
            cpo.receiveResponse(callback.id(), "{\"status_code\":1000}");
            assertTrue(cpo.inFlight().isEmpty());
            var cdr = only(cpo.cdrs(new OcpiQuery()).items());
            assertEquals(session, cdr.sessionId());
            assertTrue(cdr.totalEnergy() > 0);
        }
    }
}
