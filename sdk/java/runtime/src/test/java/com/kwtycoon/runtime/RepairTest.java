package com.kwtycoon.runtime;

import static com.kwtycoon.contract.CommandStatus.*;
import static com.kwtycoon.contract.Contract.TICK_HZ;
import static org.junit.jupiter.api.Assertions.*;

import com.kwtycoon.contract.*;
import java.time.Instant;
import java.util.List;
import java.util.Optional;
import java.util.stream.Collectors;
import org.junit.jupiter.api.Test;

/** The same trusted fault and repair calls as tools/network/test-dispatch.mjs. */
class RepairTest {
    private static final TechnicianPlan PLAN = new TechnicianPlan(1, 600 * TICK_HZ, 3 * TICK_HZ, 3 * TICK_HZ);

    private static Company quiet() {
        return Company.builder().site(new SiteConfig(1, Layout.EXPRESS).withArrivalsUntil(0)).build();
    }

    private static Optional<RepairRefusal> refusal(Company company, TechnicianDispatch dispatch) {
        return company.dispatchTechnician(dispatch).refusal(RepairRefusal.class);
    }

    @Test
    void theCatalogsNeedNoCompany() {
        var faults = Company.faultCatalog().stream().collect(Collectors.toMap(FaultEntry::kind, entry -> entry));
        assertEquals(FaultType.values().length, faults.size());
        assertEquals(FaultRecovery.RESTART, faults.get(FaultType.PAYMENT_ERROR).recovery());
        assertFalse(faults.get(FaultType.PAYMENT_ERROR).stopsCharging());
        assertEquals(FaultRecovery.HARD_RESTART, faults.get(FaultType.FIRMWARE_FAULT).recovery());
        assertEquals(FaultRecovery.RELEASE, faults.get(FaultType.STUCK_CONNECTOR).recovery());
        var theft = faults.get(FaultType.CABLE_THEFT);
        assertEquals(FaultPart.STOLEN_LEAD, theft.part());
        assertEquals(FaultCover.THEFT, theft.warranty());
        assertEquals("CX026", theft.ocpp16().vendorErrorCode());
        var vehicles = Company.vehicleCatalog();
        assertTrue(vehicles.stream().anyMatch(spec -> spec.connectors().contains(ConnectorStandard.J1772)));
        assertTrue(vehicles.stream().allMatch(spec -> spec.batteryKwh() > 0 && !spec.targets().isEmpty()));
    }

    @Test
    void refusalsAreNamedValues() {
        try (var company = quiet()) {
            company.step(TICK_HZ);
            var charger = company.equipment().get(0).id();
            var fault = new ScheduledFault(2 * TICK_HZ, charger, FaultType.PAYMENT_ERROR);
            assertEquals(Optional.empty(), company.injectFault(fault).refusal(FaultRefusal.class));
            var duplicate = company.injectFault(new ScheduledFault(2 * TICK_HZ, charger, FaultType.GROUND_FAULT));
            assertEquals(Optional.of(FaultRefusal.DUPLICATE), duplicate.refusal(FaultRefusal.class));
            assertEquals("duplicate", duplicate.reason());
            assertThrows(IllegalArgumentException.class, () -> duplicate.refusal(RepairRefusal.class));
            assertEquals(Optional.of(ArrivalRefusal.PAST_TICK),
                    company.dispatchDriver(new Arrival(1, 1, "late")).refusal(ArrivalRefusal.class));
        }
    }

    @Test
    void theTechnicianRepairsAnIncidentInItsWindow() {
        try (var company = quiet()) {
            var charger = company.equipment().get(0).id();
            company.configureScenario(new Scenario().withTechnician(PLAN)
                    .withFaults(List.of(new ScheduledFault(1, charger, FaultType.GROUND_FAULT))));
            assertThrows(IllegalArgumentException.class, () -> company.configureScenario(new Scenario()));
            long now = company.step(1).tick();
            long incident = company.activeFaults().get(0).incident();
            var dispatch = new TechnicianDispatch(charger, incident);
            assertEquals(Optional.of(RepairRefusal.UNKNOWN_INCIDENT),
                    refusal(company, new TechnicianDispatch(charger, incident + 1)));
            assertEquals(Optional.of(RepairRefusal.INVALID_WINDOW),
                    refusal(company, dispatch.withWindow(new VisitWindow(now + 2, now + 1))));
            assertEquals(Optional.of(RepairRefusal.NOT_AWAITING_APPROVAL), company.approveReturnVisit(
                    new ReturnVisitApproval(charger, new ReturnVisit(incident, 0, 0), null)).refusal(RepairRefusal.class));
            assertThrows(IllegalArgumentException.class, () -> dispatch.withPriority(256));
            var booked = dispatch.withWindow(new VisitWindow(now + 60 * TICK_HZ, now + 120 * TICK_HZ));
            assertEquals(PENDING, company.dispatchTechnician(booked).status());
            assertEquals(Optional.of(RepairRefusal.ALREADY_SCHEDULED), refusal(company, booked));
            // The technician arrives as the window opens, not before.
            for (int second = 0; second < 50; second++) company.step(TICK_HZ);
            assertEquals(1, company.activeFaults().size());
            for (int second = 0; second < 120 && !company.activeFaults().isEmpty(); second++) company.step(TICK_HZ);
            assertTrue(company.activeFaults().isEmpty());
        }
    }

    @Test
    void theOperatorApprovesTheExactReturnVisit() {
        // As in the JavaScript test, this seed fails the first visit and repairs on the second.
        try (var company = Company.builder().networkId("retry")
                .site(new SiteConfig(1, Layout.EXPRESS).withSeed(6).withRandomFaults(false).withArrivalsUntil(0))
                .at(Instant.parse("2027-05-02T12:00:00Z"))) {
            var charger = company.equipment().get(0).id();
            company.configureScenario(new Scenario()
                    .withFaults(List.of(new ScheduledFault(1, charger, FaultType.GROUND_FAULT))));
            company.step(TICK_HZ);
            var dispatch = new TechnicianDispatch(charger, company.activeFaults().get(0).incident()).withPriority(200);
            assertEquals(PENDING, company.dispatchTechnician(dispatch).status());
            assertTrue(company.returnVisits().isEmpty());
            for (int second = 0; second < 3000 && company.returnVisits().isEmpty(); second++) company.step(TICK_HZ);
            var offer = company.returnVisits().get(0);
            assertEquals(charger, offer.charger());
            assertEquals(dispatch.incident(), offer.visit().incident());
            assertTrue(offer.visit().estimatedCents() > 0);
            assertEquals(Optional.of(RepairRefusal.NEEDS_APPROVAL), refusal(company, dispatch));
            var visit = offer.visit();
            var stale = new ReturnVisit(visit.incident(), visit.revision(), visit.estimatedCents() + 1);
            assertEquals(Optional.of(RepairRefusal.VISIT_CHANGED), company.approveReturnVisit(
                    new ReturnVisitApproval(charger, stale, null)).refusal(RepairRefusal.class));
            assertEquals(PENDING, company.approveReturnVisit(offer).status());
            assertTrue(company.returnVisits().isEmpty());
            for (int second = 0; second < 3000 && !company.activeFaults().isEmpty(); second++) company.step(TICK_HZ);
            assertTrue(company.activeFaults().isEmpty());
        }
    }

    @Test
    void aRestartClearsAFirmwareFault() {
        try (var company = quiet()) {
            var charger = company.equipment().get(0).id();
            company.injectFault(new ScheduledFault(1, charger, FaultType.FIRMWARE_FAULT));
            company.step(1);
            // The restart can fail, so retry.
            for (int attempt = 1; !company.activeFaults().isEmpty(); attempt++) {
                assertTrue(attempt <= 5, "restarts did not clear the fault");
                assertNotEquals(REJECTED, company.restartCharger(charger).status());
                assertTrue(company.activeFaults().get(0).restarting());
                for (int second = 0; second < 600 && company.activeFaults().stream().anyMatch(ActiveFault::restarting);
                        second++) {
                    company.step(TICK_HZ);
                }
            }
            assertNotEquals(REJECTED, company.restartCharger(charger, ResetMode.SOFT).status());
        }
    }

    @Test
    void theHostMovesASitesTimezone() {
        try (var company = Company.builder().site(1, Layout.EXPRESS).build()) {
            company.players().join("a", Instant.EPOCH);
            company.setUtcOffset(1, 3600);
            company.setUtcOffset(1, 3600);
            var site = Json.parse(company.players().poll("a", Instant.EPOCH, "{}").snapshot()).getAsJsonObject()
                    .getAsJsonArray("sites").get(0).getAsJsonObject();
            assertEquals(3600, site.get("utc_offset_seconds").getAsInt());
            assertThrows(IllegalArgumentException.class, () -> company.setUtcOffset(2, 0));
        }
    }
}
