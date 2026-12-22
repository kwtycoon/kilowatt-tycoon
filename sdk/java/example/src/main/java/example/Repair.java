package example;

import com.kwtycoon.contract.*;
import com.kwtycoon.runtime.Company;

/** Break a charger, look up how that fault clears and get it back in service. */
public final class Repair {
    private static final int LIMIT_SECONDS = 3 * 3600;

    public static void main(String[] args) {
        try (var company = Company.builder().site(new SiteConfig(1, Layout.EXPRESS).withArrivalsUntil(0L)).build()) {
            var charger = company.equipment().get(0).id();
            var injected = company.injectFault(new ScheduledFault(1, charger, FaultType.GROUND_FAULT));
            injected.refusal(FaultRefusal.class).ifPresent(reason -> {
                throw new IllegalStateException("No fault: " + reason);
            });
            company.step(1);
            for (int second = 0; second < LIMIT_SECONDS; second++) {
                if (company.activeFaults().isEmpty()) {
                    System.out.println("Back in service at tick " + company.clock().tick());
                    return;
                }
                service(company);
                company.step(Contract.TICK_HZ);
            }
            throw new IllegalStateException("Still out of service");
        }
    }

    private static void service(Company company) {
        // A repair can fail. This operator accepts every return visit at its estimate.
        for (var offer : company.returnVisits()) {
            System.out.printf("Sending again for $%.2f%n", offer.visit().estimatedCents() / 100.0);
            company.approveReturnVisit(offer);
        }
        for (var active : company.activeFaults()) {
            if (active.fault() == null || active.restarting()) continue;
            var entry = Company.faultCatalog().stream()
                    .filter(fault -> fault.kind() == active.fault()).findFirst().orElseThrow();
            if (!entry.needsTechnician()) {
                company.restartCharger(active.charger());
            } else if (active.incident() != null) {
                var outcome = company.dispatchTechnician(new TechnicianDispatch(active.charger(), active.incident()));
                var refusal = outcome.refusal(RepairRefusal.class);
                if (refusal.isEmpty()) {
                    System.out.println("Technician booked for " + entry.name());
                } else if (refusal.get() != RepairRefusal.ALREADY_SCHEDULED) {
                    throw new IllegalStateException("Technician refused: " + refusal.get());
                }
            }
        }
    }
}
