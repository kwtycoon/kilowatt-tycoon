// A loopback-only OCPP 1.6J exchange. The SDK owns the station and its meter.
// This fixture's CSMS answers one outstanding CALL at a time.
import com.kwtycoon.contract.*;
import com.kwtycoon.runtime.Company;
import com.kwtycoon.runtime.OcppStation;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.WebSocket;
import java.time.Duration;
import java.time.Instant;
import java.util.concurrent.CompletionStage;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

final class SteVeCheck implements WebSocket.Listener {
    private static final OcppVersion VERSION = OcppVersion.V16;
    private static final String TAG = "KWT-TAG";
    private static final String VISIT = "visit-00000";
    private static final double LIMIT_KW = 20;
    private final LinkedBlockingQueue<String> replies = new LinkedBlockingQueue<>();
    private final StringBuilder frame = new StringBuilder();

    @Override
    public CompletionStage<?> onText(WebSocket socket, CharSequence data, boolean last) {
        frame.append(data);
        if (last) {
            replies.add(frame.toString());
            frame.setLength(0);
        }
        socket.request(1);
        return null;
    }

    private void exchange(WebSocket socket, OcppStation station) throws Exception {
        while (true) {
            var calls = station.takeOutbound();
            if (calls.isEmpty()) return;
            for (String call : calls) {
                socket.sendText(call, true).get(10, TimeUnit.SECONDS);
                String reply = replies.poll(10, TimeUnit.SECONDS);
                if (reply == null) throw new IllegalStateException("No CSMS reply");
                station.receive(reply);
            }
            for (var command : station.commands()) {
                if (command.operation() instanceof Operation.Authorize auth
                        && VISIT.equals(auth.visit()) && auth.allow()) {
                    check(command.allow());
                } else {
                    command.deny();
                    throw new IllegalStateException("Unexpected peer request");
                }
            }
        }
    }

    private static void check(CommandOutcome outcome) {
        if (outcome.status() == CommandStatus.REJECTED) throw new IllegalStateException(outcome.reason());
    }

    private long charge(Company company, WebSocket socket, OcppStation station) throws Exception {
        if (!VERSION.wireName().equals(socket.getSubprotocol())) throw new IllegalStateException("Wrong protocol");
        station.connected();
        long cursor = 0;
        boolean stopping = false;
        while (company.wake(Instant.now()).tick() < 90 * Contract.TICK_HZ) {
            exchange(socket, station);
            var batch = company.eventsSince(cursor);
            for (var entry : batch.events()) {
                if (!stopping && entry.event() instanceof Transition.MeterUpdated meter
                        && meter.energyWh() >= 20) {
                    if (meter.powerKw() != LIMIT_KW) throw new IllegalStateException("Limit did not reach meter");
                    check(company.operate(new Operation.Stop(meter.session())));
                    stopping = true;
                } else if (entry.event() instanceof Transition.ChargingStopped stop) {
                    if (!stopping || !Boolean.TRUE.equals(stop.remote()) || station.inFlight().isPresent()) {
                        throw new IllegalStateException("Unexpected or unacknowledged stop");
                    }
                    return Math.round(stop.reading().meterWh());
                }
            }
            cursor = batch.through();
            Thread.sleep(50);
        }
        throw new IllegalStateException("No completed transaction");
    }

    public static void main(String[] args) throws Exception {
        var site = new SiteConfig(23, Layout.EXPRESS).withSupervised(true)
                .withTrafficProfile(TrafficProfile.ACCELERATED).withArrivalsUntil(1);
        try (var company = Company.builder().networkId("steve").site(site).live()) {
            var id = company.equipment().get(0).id();
            var station = company.attachOcpp(id, VERSION);
            station.bindToken(TAG, VISIT);
            check(company.operate(new Operation.Limit(id, LIMIT_KW, null)));
            var listener = new SteVeCheck();
            var socket = HttpClient.newHttpClient().newWebSocketBuilder().subprotocols(VERSION.wireName())
                    .connectTimeout(Duration.ofSeconds(10)).buildAsync(URI.create(args[0]), listener).join();
            try {
                System.out.println(listener.charge(company, socket, station));
                socket.sendClose(WebSocket.NORMAL_CLOSURE, "done").get(5, TimeUnit.SECONDS);
            } finally {
                station.disconnected();
                socket.abort();
            }
        }
    }
}
