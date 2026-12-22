package example;

import com.kwtycoon.contract.*;

/** An application-specific adapter. This file compiles against kwt-contract alone. */
final class Controller {
    private static final double CAP_KW = 20;
    private long cursor;
    private SessionId session;
    private long limitTick;
    private double beforeWh;
    private boolean capped;

    boolean service(Simulator simulator) {
        var batch = simulator.eventsSince(cursor);
        for (var entry : batch.events()) {
            var event = entry.event();
            if (event instanceof Transition.AuthorizationRequested request) {
                send(simulator, new Operation.Authorize(request.attempt(), request.visit(), true));
                System.out.println("Authorized " + request.visit());
            } else if (event instanceof Transition.ChargingStarted start) {
                session = start.session();
            } else if (event instanceof Transition.MeterUpdated meter && meter.session().equals(session)) {
                if (limitTick == 0 && meter.powerKw() > CAP_KW) {
                    beforeWh = meter.meterWh();
                    limitTick = send(simulator,
                            new Operation.Constraint(session.charger(), "example", CAP_KW, null)).tick();
                } else if (limitTick > 0 && entry.tick() > limitTick && !capped && meter.powerKw() > 0) {
                    if (meter.powerKw() > CAP_KW || meter.meterWh() <= beforeWh) {
                        throw new IllegalStateException("Limit not reflected at the meter");
                    }
                    capped = true;
                    System.out.printf("Meter advanced at %.1f kW. Requesting stop.%n", meter.powerKw());
                    send(simulator, new Operation.Stop(session));
                }
            } else if (event instanceof Transition.ChargingStopped end && end.reading().session().equals(session)) {
                if (!capped || !Boolean.TRUE.equals(end.remote())) {
                    throw new IllegalStateException("Unexpected end of charge");
                }
                System.out.printf("Stopped at tick %d with %.2f Wh delivered.%n", entry.tick(), end.reading().energyWh());
                return true;
            }
        }
        // The results of commands sent above belong to the next batch.
        cursor = batch.through();
        return false;
    }

    private static CommandOutcome send(Simulator simulator, Operation operation) {
        var result = simulator.operate(operation);
        if (result.status() == CommandStatus.REJECTED) throw new IllegalStateException(result.reason());
        return result;
    }
}
