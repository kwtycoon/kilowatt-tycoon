package com.kwtycoon.runtime;

import com.kwtycoon.contract.OpenAdrOutbound;
import com.kwtycoon.contract.OpenAdrQuery;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;

/** A virtual end node. The application exchanges JSON with its authenticated OpenADR VTN. */
public final class OpenAdrVen extends ProtocolAdapter {
    /** Repeated targets are significant. Encode each query parameter separately. */
    public record Parameter(OpenAdrQuery name, String value) {}

    OpenAdrVen(Reactor reactor, int index) {
        super(reactor, index, "open_adr");
    }

    public Optional<String> venId() {
        return Optional.ofNullable(Json.CODEC.fromJson(read("ven_id"), String.class));
    }

    /** Query parameters for a page of GET /events. */
    public List<Parameter> eventsQuery(int skip) {
        var result = new ArrayList<Parameter>();
        for (var item : call("events_query", skip).getAsJsonArray()) {
            var pair = item.getAsJsonArray();
            result.add(new Parameter(OpenAdrQuery.fromWireName(pair.get(0).getAsString()), pair.get(1).getAsString()));
        }
        return List.copyOf(result);
    }

    /** Submit all pages together as one JSON array. Omitted events are cancelled. */
    public void receiveEvents(String eventsJson) {
        call("receive_events", Json.parse(eventsJson));
    }

    /** POST each body to its logical VTN path and acknowledge the created object. */
    public List<OpenAdrOutbound> takeOutbound() {
        return List.of(Json.CODEC.fromJson(read("outbound"), OpenAdrOutbound[].class));
    }

    public void receiveResponse(long id, String bodyJson) {
        var response = Json.tag("id", id);
        response.add("body", Json.parse(bodyJson));
        call("response", response);
    }

    public void retry(long id) { call("retry", id); }
    public long missedReports() { return read("missed_reports").getAsLong(); }
}
