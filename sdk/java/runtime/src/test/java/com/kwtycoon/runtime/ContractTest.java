package com.kwtycoon.runtime;

import static org.junit.jupiter.api.Assertions.*;

import com.google.gson.JsonParser;
import com.kwtycoon.contract.*;
import java.io.InputStreamReader;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.List;
import org.junit.jupiter.api.Test;

class ContractTest {
    @Test
    void everyWireTagBindsToAConcreteJavaRecord() throws Exception {
        try (var in = Contract.class.getResourceAsStream("embedding.schema.json")) {
            assertNotNull(in);
            var schema = JsonParser.parseReader(new InputStreamReader(in, StandardCharsets.UTF_8)).getAsJsonObject();
            var defs = schema.getAsJsonObject("definitions");
            var operations = defs.getAsJsonObject("Operation").getAsJsonArray("oneOf");
            var transitions = defs.getAsJsonObject("Transition").getAsJsonArray("oneOf");
            assertEquals(operations.size(), Operation.Kind.values().length);
            assertEquals(transitions.size(), Transition.Kind.values().length);
            for (var variant : operations) {
                var kind = Json.CODEC.fromJson(variant.getAsJsonObject().getAsJsonObject("properties")
                        .getAsJsonObject("kind").get("const"), Operation.Kind.class);
                assertTrue(kind.model().isRecord());
            }
            for (var variant : transitions) {
                var kind = Json.CODEC.fromJson(variant.getAsJsonObject().getAsJsonArray("required").get(0),
                        Transition.Kind.class);
                assertTrue(kind.model().isRecord());
            }
            var contract = schema.getAsJsonObject("x-kwt");
            assertTrue(Contract.supports(contract.get("interface").getAsInt(), contract.get("tick_hz").getAsInt()));
            assertFalse(Contract.supports(Contract.INTERFACE_VERSION + 1, Contract.TICK_HZ));
        }
    }

    @Test
    void locationsAndLiteralWireValuesMatchTheOtherHosts() {
        assertEquals(List.of(Layout.EXPRESS, Layout.EDISON), CampaignLocation.QUICK_CHARGE_EXPRESS.layouts());
        assertEquals("QuickCharge Express", CampaignLocation.QUICK_CHARGE_EXPRESS.displayName());
        assertTrue(CampaignLocation.CANAL_STREET.layouts().isEmpty());
        assertEquals(Layout.values().length, Arrays.stream(CampaignLocation.values())
                .flatMap(location -> location.layouts().stream()).distinct().count());
        var operation = new Operation.PowerCycle(new ChargerId(23, 1), ResetMode.ON_IDLE);
        assertEquals(JsonParser.parseString("""
                {"kind":"power_cycle","charger":{"location":23,"serial":1},"mode":"on_idle"}
                """), Json.operation(operation));
        assertThrows(IllegalArgumentException.class, () -> new ChargerId(-1, 1));
        assertThrows(NullPointerException.class, () -> new Operation.Stop(null));
    }

    @Test
    void protocolConstantsAreTheWireValuesFromRust() {
        assertEquals("ocpp1.6", OcppVersion.V16.wireName());
        assertEquals(OcppVersion.V201, OcppVersion.fromWireName("ocpp2.0.1"));
        assertThrows(IllegalArgumentException.class, () -> OcppVersion.fromWireName("1.6"));
        assertTrue(OcppVersion.V16.actions().contains(OcppAction.START_TRANSACTION));
        assertFalse(OcppVersion.V16.actions().contains(OcppAction.TRANSACTION_EVENT));
        assertTrue(OcppVersion.V201.actions().contains(OcppAction.TRANSACTION_EVENT));
        assertTrue(OcppVersion.V201.hostActions().contains(OcppAction.DATA_TRANSFER));
        assertEquals("Energy.Active.Import.Register", OcppMeasurand.ENERGY_ACTIVE_IMPORT_REGISTER.wireName());
        assertEquals(200, Contract.OCPP_MAX_STACK_LEVEL);
        assertEquals("2.3.0", Contract.OCPI_VERSION);
        assertEquals("chargingprofiles", OcpiModule.CHARGING_PROFILES.wireName());
        assertEquals("commands/STOP_SESSION", OcpiRequest.command(OcpiCommand.STOP_SESSION, "one", "{}").path());
        assertEquals(1000, OcpiStatus.SUCCESS);
        assertEquals("3.1.0", Contract.OPEN_ADR_VERSION);
        assertEquals("programID", OpenAdrQuery.PROGRAM_ID.wireName());
        assertEquals("events", OpenAdrPath.EVENTS.wireName());
    }

    @Test
    void resumedMeterMatchesTheNativeAndWebFixture() {
        var site = new SiteConfig(23, Layout.EXPRESS).withTrafficProfile(TrafficProfile.ACCELERATED)
                .withArrivalsUntil(1);
        String saved;
        try (var company = Company.builder().networkId("fixture").site(site).build()) {
            var first = company.equipment().get(0).id();
            assertEquals(CommandStatus.APPLIED, company.operate(new Operation.Limit(first, 17.25, null)).status());
            for (int i = 0; i < 25; i++) company.step(Contract.TICK_HZ);
            saved = company.checkpoint();
        }
        try (var company = Company.restore(saved)) {
            for (int i = 0; i < 25; i++) company.step(Contract.TICK_HZ);
            var events = company.eventsSince(0);
            var last = events.events().get(events.events().size() - 1);
            assertEquals(1500, last.tick());
            assertEquals(894, events.through());
            var meter = assertInstanceOf(Transition.MeterUpdated.class, last.event());
            assertEquals(17.25, meter.powerKw());
            assertEquals(141.67360961437225, meter.energyWh(), 1e-6);
            var report = company.businessReport().locations().get(0).chargers().get(0);
            assertEquals(meter.energyWh(), report.energyWh());
        }
    }
}
