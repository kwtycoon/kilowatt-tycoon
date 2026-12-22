package example;

import com.kwtycoon.contract.*;
import com.kwtycoon.runtime.Company;

/** The application owns the clock. The controller sees only the simulator contract. */
public final class Station {
    public static void main(String[] args) {
        var site = new SiteConfig(23, Layout.EXPRESS)
                .withSupervised(true)
                .withTrafficProfile(TrafficProfile.ACCELERATED)
                .withArrivalsUntil(1L);
        try (var company = Company.builder().networkId("demo").site(site).build()) {
            System.out.println("Running " + company.equipment().size() + " chargers");
            var controller = new Controller();
            for (int second = 0; second < 120; second++) {
                company.step(Contract.TICK_HZ);
                if (controller.service(company)) return;
            }
            throw new IllegalStateException("No completed charge in two simulated minutes");
        }
    }
}
