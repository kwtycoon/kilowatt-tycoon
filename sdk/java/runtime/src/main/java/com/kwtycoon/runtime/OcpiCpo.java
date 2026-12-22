package com.kwtycoon.runtime;

import com.google.gson.JsonObject;
import com.kwtycoon.contract.*;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/**
 * The network's OCPI operator. The application authenticates each request
 * and resolves module paths and callback URLs against approved peers.
 */
public final class OcpiCpo extends ProtocolAdapter {
    OcpiCpo(Reactor reactor, int index) {
        super(reactor, index, "ocpi");
    }

    private static JsonObject encode(OcpiRequest request) {
        var value = Json.CODEC.toJsonTree(request).getAsJsonObject();
        // Keep nulls inside the peer's document even when omitted Java options default.
        if (request.body() != null) value.add("body", Json.parse(request.body().json()));
        return value;
    }

    public OcpiResponse handleRequest(OcpiRequest request) {
        return Json.CODEC.fromJson(call("request", encode(request)), OcpiResponse.class);
    }

    /** Read a single page through the same party and date filters as an HTTP request. */
    private <T> OcpiPage<T> page(OcpiModule module, OcpiQuery query, Class<T> type) {
        var response = handleRequest(OcpiRequest.get(module).withQuery(query));
        if (response.body().statusCode() != OcpiStatus.SUCCESS) {
            throw new IllegalArgumentException(response.body().statusMessage());
        }
        var items = new ArrayList<T>();
        for (var item : Json.parse(response.body().data().json()).getAsJsonArray()) {
            items.add(Json.CODEC.fromJson(item, type));
        }
        long total = Long.parseLong(response.headers().get("X-Total-Count"));
        long following = (query.offset() == null ? 0 : query.offset()) + items.size();
        return new OcpiPage<>(items, total, following < total ? Optional.of(query.withOffset(following)) : Optional.empty());
    }

    public OcpiPage<OcpiLocation> locations(OcpiQuery query) {
        return page(OcpiModule.LOCATIONS, query, OcpiLocation.class);
    }

    public OcpiPage<OcpiTariff> tariffs(OcpiQuery query) {
        return page(OcpiModule.TARIFFS, query, OcpiTariff.class);
    }

    public OcpiPage<OcpiSession> sessions(OcpiQuery query) {
        return page(OcpiModule.SESSIONS, query, OcpiSession.class);
    }

    public OcpiPage<OcpiCdr> cdrs(OcpiQuery query) {
        return page(OcpiModule.CDRS, query, OcpiCdr.class);
    }

    /** Encode the OCPI envelope alone. Forward status and headers at the HTTP layer. */
    public static String responseJson(OcpiResponse response) {
        var value = Json.CODEC.toJsonTree(response.body()).getAsJsonObject();
        if (response.body().data() != null) value.add("data", Json.parse(response.body().data().json()));
        return value.toString();
    }

    public OcpiResponse credentials(OcpiRequest request, boolean registered, String localToken) {
        var data = Json.tag("request", encode(request));
        data.addProperty("registered", registered);
        data.addProperty("local_token", localToken);
        return Json.CODEC.fromJson(call("credentials", data), OcpiResponse.class);
    }

    public Optional<MeterReading> meter(String sessionId) {
        return Optional.ofNullable(Json.CODEC.fromJson(call("meter", sessionId), MeterReading.class));
    }

    public int importTokens(OcpiParty party, String pageJson) {
        var data = Json.tag("country", party.countryCode());
        data.addProperty("party", party.partyId());
        data.add("page", Json.parse(pageJson));
        return call("import_tokens", data).getAsInt();
    }

    public void bindToken(OcpiTokenIdentity token, String visit) {
        record Binding(OcpiTokenIdentity token, String visit) {}
        call("bind_token", new Binding(token, visit));
    }

    public void unbindToken(OcpiTokenIdentity token) { call("unbind_token", token); }

    public void authorize(AttemptId attempt, OcpiTokenIdentity token) {
        record Presentation(AttemptId attempt, OcpiTokenIdentity token) {}
        call("authorize", new Presentation(attempt, token));
    }

    public List<OcpiOutbound> takeOutbound() {
        return List.of(Json.CODEC.fromJson(read("outbound"), OcpiOutbound[].class));
    }

    public List<OcpiOutbound> inFlight() {
        return List.of(Json.CODEC.fromJson(read("in_flight"), OcpiOutbound[].class));
    }

    public void receiveResponse(long id, String bodyJson) {
        var response = Json.tag("id", id);
        response.add("body", Json.parse(bodyJson));
        call("response", response);
    }

    public void authorizationOffline(long id) { call("authorization_offline", id); }
    public void retry(long id) { call("retry", id); }
}
