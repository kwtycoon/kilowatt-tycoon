package com.kwtycoon.runtime;

import com.google.gson.JsonElement;
import com.google.gson.JsonPrimitive;
import com.kwtycoon.contract.CommandOutcome;
import com.kwtycoon.contract.Operation;
import com.kwtycoon.contract.ProtocolCommand;
import java.util.ArrayList;
import java.util.List;

/** A company-owned adapter. The host authenticates peers and transports the wire messages. */
public abstract sealed class ProtocolAdapter permits OcppStation, OcpiCpo, OpenAdrVen {
    private final Reactor reactor;
    private final int index;
    private final String protocol;

    ProtocolAdapter(Reactor reactor, int index, String protocol) {
        this.reactor = reactor;
        this.index = index;
        this.protocol = protocol;
    }

    private JsonElement invoke(JsonElement action) {
        var message = Json.tag("index", index);
        message.add("action", action);
        return reactor.call("adapter", message);
    }

    final JsonElement read(String method) {
        return invoke(Json.tag(protocol, method));
    }

    final JsonElement call(String method, Object value) {
        return invoke(Json.tag(protocol, Json.tag(method, value)));
    }

    /**
     * Inspect unissued commands without taking ownership. They survive checkpoints.
     * An expired or previously decided command rejects further decisions.
     */
    public final List<ProtocolCommand> commands() {
        var commands = new ArrayList<ProtocolCommand>();
        for (var item : invoke(new JsonPrimitive("commands")).getAsJsonArray()) {
            var value = item.getAsJsonObject();
            commands.add(new Pending(value.get("id").getAsLong(),
                    Json.operation(value.getAsJsonObject("operation")), this));
        }
        return List.copyOf(commands);
    }

    private record Pending(long id, Operation operation, ProtocolAdapter owner) implements ProtocolCommand {
        private record Decision(long id, boolean allowed) {}

        private CommandOutcome decide(boolean allowed) {
            var result = owner.invoke(Json.tag("decide", new Decision(id, allowed)));
            return Json.CODEC.fromJson(result, CommandOutcome.class);
        }

        public CommandOutcome allow() { return decide(true); }
        public CommandOutcome deny() { return decide(false); }
    }
}
