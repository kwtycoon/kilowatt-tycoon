package com.kwtycoon.runtime;

import com.kwtycoon.contract.*;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.function.Supplier;

/**
 * A private headless simulation. The application supplies time and owns I/O.
 * Each call runs atomically on this instance. Use one clock owner per company.
 */
public final class Company implements Simulator, AutoCloseable {
    private final Reactor reactor;
    private final String networkId;
    private final Players players;
    private final List<OcppStation> stations = new ArrayList<>();
    private OcpiCpo cpo;
    private OpenAdrVen ven;

    /** Read once from the guest. The catalogs belong to the build, not to a company. */
    private static final class Catalogs {
        private static final List<FaultEntry> FAULTS;
        private static final List<VehicleSpec> VEHICLES;

        static {
            try (var guest = new Reactor()) {
                FAULTS = List.of(Json.CODEC.fromJson(guest.read("fault_catalog"), FaultEntry[].class));
                VEHICLES = List.of(Json.CODEC.fromJson(guest.read("vehicle_catalog"), VehicleSpec[].class));
            }
        }
    }

    private record StationConfig(ChargerId charger, OcppVersion version) {}

    private record UtcOffset(long site, int offsetSeconds) {}

    private Company(String method, Supplier<Object> input) {
        reactor = new Reactor();
        try {
            networkId = reactor.call(method, input.get()).getAsString();
            players = new Players(reactor);
            int index = 0;
            for (var entry : reactor.read("adapters").getAsJsonArray()) {
                if (entry.isJsonObject()) {
                    var config = Json.CODEC.fromJson(entry.getAsJsonObject().get("ocpp"), StationConfig.class);
                    stations.add(new OcppStation(reactor, index, config.charger(), config.version()));
                } else {
                    switch (entry.getAsString()) {
                        case "ocpi" -> cpo = new OcpiCpo(reactor, index);
                        case "open_adr" -> ven = new OpenAdrVen(reactor, index);
                        default -> throw new IllegalStateException("Unknown adapter");
                    }
                }
                index++;
            }
        } catch (RuntimeException | Error e) {
            reactor.close();
            throw e;
        }
    }

    public static Builder builder() {
        return new Builder();
    }

    /** Every fault kind: what it stops, how it clears and how OCPP reports it. Needs no company. */
    public static List<FaultEntry> faultCatalog() {
        return Catalogs.FAULTS;
    }

    /** Every vehicle model, with the connectors it takes and the stops its drivers make. Needs no company. */
    public static List<VehicleSpec> vehicleCatalog() {
        return Catalogs.VEHICLES;
    }

    /** Restore the company, player grants, adapter queues and deduplication history together. */
    public static Company restore(String checkpoint) {
        return new Company("restore", () -> Json.parse(checkpoint));
    }

    /** Configure sites before starting. Every site ID must be positive and unique. */
    public static final class Builder {
        private record Config(String networkId, List<SiteConfig> sites, Long nowMs) {}

        private String networkId = "local";
        private final List<SiteConfig> sites = new ArrayList<>();

        private Builder() {}

        public Builder networkId(String id) {
            networkId = Objects.requireNonNull(id);
            return this;
        }

        public Builder site(long id, Layout layout) {
            return site(new SiteConfig(id, layout));
        }

        public Builder site(SiteConfig config) {
            sites.add(Objects.requireNonNull(config));
            return this;
        }

        /** Start at the fixed simulation epoch for deterministic stepping. */
        public Company build() {
            return new Company("create", () -> new Config(networkId, sites, null));
        }

        /** Anchor tick zero to the beginning of the given UTC second. */
        public Company at(Instant epoch) {
            return new Company("create", () -> new Config(networkId, sites, epoch.toEpochMilli()));
        }

        /** Anchor to UTC after module startup. The application calls wake to drive time. */
        public Company live() {
            return new Company("create", () -> new Config(networkId, sites, System.currentTimeMillis()));
        }
    }

    @Override
    public String networkId() {
        return networkId;
    }

    @Override
    public NetworkClock clock() {
        return Json.CODEC.fromJson(reactor.read("clock"), NetworkClock.class);
    }

    /** Run up to one simulated second of fixed steps. */
    public NetworkClock step(int ticks) {
        if (ticks < 0 || ticks > Contract.TICK_HZ) {
            throw new IllegalArgumentException("Expected 0.." + Contract.TICK_HZ + " ticks");
        }
        return Json.CODEC.fromJson(reactor.call("step", ticks), NetworkClock.class);
    }

    /**
     * Catch up to a timestamp, at most one simulated second per call.
     * If nextTickMs is already due, service peers and call again. Never rewinds.
     */
    public NetworkClock wake(Instant now) {
        return Json.CODEC.fromJson(reactor.call("wake", now.toEpochMilli()), NetworkClock.class);
    }

    @Override
    public List<InstalledCharger> equipment() {
        return List.of(Json.CODEC.fromJson(reactor.read("equipment"), InstalledCharger[].class));
    }

    @Override
    public List<ActiveFault> activeFaults() {
        return List.of(Json.CODEC.fromJson(reactor.read("active_faults"), ActiveFault[].class));
    }

    @Override
    public long eventCursor() {
        return reactor.read("event_cursor").getAsLong();
    }

    @Override
    public EventBatch eventsSince(long cursor) {
        return Json.CODEC.fromJson(reactor.call("events_since", cursor), EventBatch.class);
    }

    @Override
    public CommandOutcome operate(Operation operation) {
        return Json.CODEC.fromJson(reactor.call("operate", Json.operation(operation)), CommandOutcome.class);
    }

    /**
     * Replace fixture traffic and schedule deterministic inputs. Call once, before the first step
     * and before queueing any input.
     */
    public void configureScenario(Scenario scenario) {
        reactor.call("configure_scenario", scenario);
    }

    /**
     * Apply a timezone change on a whole second, as the new offset east of UTC.
     * Repeating the current offset is harmless.
     */
    public void setUtcOffset(long site, int offsetSeconds) {
        reactor.call("set_utc_offset", new UtcOffset(site, offsetSeconds));
    }

    /** Queue an arrival on a future simulation tick. A refusal is an {@link ArrivalRefusal}. */
    public CommandOutcome dispatchDriver(Arrival arrival) {
        return Json.CODEC.fromJson(reactor.call("arrive", arrival), CommandOutcome.class);
    }

    /** Queue a physical incident on a future simulation tick. A refusal is a {@link FaultRefusal}. */
    public CommandOutcome injectFault(ScheduledFault fault) {
        return Json.CODEC.fromJson(reactor.call("fault", fault), CommandOutcome.class);
    }

    /** The player's restart: soft, or hard where the fault needs it. */
    public CommandOutcome restartCharger(ChargerId charger) {
        return operate(new Operation.Reset(charger));
    }

    /** Power cycle the controller in this mode. */
    public CommandOutcome restartCharger(ChargerId charger, ResetMode mode) {
        return operate(new Operation.PowerCycle(charger, mode));
    }

    /**
     * Book the technician for an open incident. A refusal is a {@link RepairRefusal}. After a failed
     * visit that is NEEDS_APPROVAL: use {@link #returnVisits} and {@link #approveReturnVisit}.
     */
    public CommandOutcome dispatchTechnician(TechnicianDispatch dispatch) {
        return Json.CODEC.fromJson(reactor.call("schedule_repair", dispatch), CommandOutcome.class);
    }

    /** Failed visits that wait for approval, each with its current estimate. Show one, then approve it. */
    public List<ReturnVisitApproval> returnVisits() {
        return List.of(Json.CODEC.fromJson(reactor.read("return_visits"), ReturnVisitApproval[].class));
    }

    /** Send the technician again at the listed estimate. A refusal is a {@link RepairRefusal}. */
    public CommandOutcome approveReturnVisit(ReturnVisitApproval approval) {
        return Json.CODEC.fromJson(reactor.call("approve_return_visit", approval), CommandOutcome.class);
    }

    public BusinessReport businessReport() {
        return Json.CODEC.fromJson(reactor.read("business_report"), BusinessReport.class);
    }

    /** Provision one station per charger before the first vehicle arrives. */
    public synchronized OcppStation attachOcpp(ChargerId charger, OcppVersion version) {
        var config = new StationConfig(Objects.requireNonNull(charger), Objects.requireNonNull(version));
        int index = reactor.call("attach", Json.tag("ocpp", config)).getAsInt();
        var station = new OcppStation(reactor, index, charger, version);
        stations.add(station);
        return station;
    }

    public synchronized List<OcppStation> ocppStations() {
        return List.copyOf(stations);
    }

    /** Configure the network's roaming operator. Authenticate and scope peers in the host. */
    public synchronized OcpiCpo attachOcpi(OcpiConfig config) {
        int index = reactor.call("attach", Json.tag("ocpi", config)).getAsInt();
        cpo = new OcpiCpo(reactor, index);
        return cpo;
    }

    public synchronized Optional<OcpiCpo> ocpi() {
        return Optional.ofNullable(cpo);
    }

    /** Map participating site IDs to resources in the utility's program. */
    public synchronized OpenAdrVen attachOpenAdr(OpenAdrConfig config) {
        int index = reactor.call("attach", Json.tag("open_adr", config)).getAsInt();
        ven = new OpenAdrVen(reactor, index);
        return ven;
    }

    public synchronized Optional<OpenAdrVen> openAdr() {
        return Optional.ofNullable(ven);
    }

    /** Only expose this restricted interface to the application's game routes. */
    public Players players() {
        return players;
    }

    /** Save after at least one completed tick. Contains private player tokens. */
    public String checkpoint() {
        return reactor.read("checkpoint").toString();
    }

    @Override
    public void close() {
        reactor.close();
    }
}
