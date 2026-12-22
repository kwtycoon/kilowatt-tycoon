package com.kwtycoon.runtime;

import com.kwtycoon.contract.*;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;

/**
 * One charger speaking OCPP-J. Use version().wireName() for WebSocket negotiation.
 * The application owns the socket and delivers complete text messages in order.
 */
public final class OcppStation extends ProtocolAdapter {
    private final ChargerId charger;
    private final OcppVersion version;

    OcppStation(Reactor reactor, int index, ChargerId charger, OcppVersion version) {
        super(reactor, index, "ocpp");
        this.charger = charger;
        this.version = version;
    }

    public ChargerId charger() { return charger; }
    public OcppVersion version() { return version; }
    public boolean powered() { return read("powered").getAsBoolean(); }
    public boolean reachable() { return read("reachable").getAsBoolean(); }
    public boolean retired() { return read("retired").getAsBoolean(); }

    /** Close the transport while offline. Reconnect on recovery, except for a retired cabinet. */
    public Optional<OfflineReason> offlineReason() {
        return Optional.ofNullable(Json.CODEC.fromJson(read("offline_reason"), OfflineReason.class));
    }

    /** Signal a successful WebSocket handshake. */
    public void connected() { read("connected"); }
    public void disconnected() { read("disconnected"); }

    /** Use EXTERNAL when OCPI or another host policy owns admission for this cabinet. */
    public void admission(OcppAdmission mode) { call("admission", mode); }

    public void bindToken(String token, String visit) {
        record Binding(String token, String visit) {}
        call("bind_token", new Binding(token, visit));
    }

    public void unbindToken(String token) { call("unbind_token", token); }
    public void receive(String frame) { call("receive", frame); }

    public List<String> takeOutbound() {
        return List.of(Json.CODEC.fromJson(read("outbound"), String[].class));
    }

    /** An unanswered station CALL may still have been received by the CSMS. */
    public Optional<String> inFlight() {
        return Optional.ofNullable(Json.CODEC.fromJson(read("in_flight"), String.class));
    }

    /** Queue a host-originated station CALL and return its correlation ID. */
    public String send(OcppAction action, String payloadJson) {
        var request = Json.tag("action", action);
        request.add("payload", Json.parse(payloadJson));
        return call("send", request).getAsString();
    }

    /** Device operations such as firmware updates require explicit host handling. */
    public List<String> takeHostRequests() {
        return List.of(Json.CODEC.fromJson(read("host_requests"), String[].class));
    }

    public Map<String, OcppAction> pendingHostRequests() {
        var pending = new HashMap<String, OcppAction>();
        read("pending_host_requests").getAsJsonObject().entrySet().forEach(entry ->
                pending.put(entry.getKey(), Json.CODEC.fromJson(entry.getValue(), OcppAction.class)));
        return Map.copyOf(pending);
    }

    public void hostReply(String id, String payloadJson) {
        var response = Json.tag("id", id);
        response.add("payload", Json.parse(payloadJson));
        call("host_reply", response);
    }

    public void hostUnavailable(String id) { call("host_unavailable", id); }

    public List<String> takeHostResults() {
        return List.of(Json.CODEC.fromJson(read("host_results"), String[].class));
    }
}
