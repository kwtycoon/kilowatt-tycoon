package com.kwtycoon.runtime;

import com.google.gson.FieldNamingPolicy;
import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonDeserializer;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParseException;
import com.google.gson.JsonPrimitive;
import com.google.gson.JsonSerializer;
import com.google.gson.Strictness;
import com.kwtycoon.contract.Connector;
import com.kwtycoon.contract.ConnectorId;
import com.kwtycoon.contract.ConnectorStandard;
import com.kwtycoon.contract.JsonBody;
import com.kwtycoon.contract.Operation;
import com.kwtycoon.contract.Pad;
import com.kwtycoon.contract.Transition;
import com.kwtycoon.contract.VisitWindow;
import com.kwtycoon.contract.WireValue;
import java.time.Instant;
import java.util.Objects;

/** Serde's enum tags and tuples stay out of the public Java model. */
final class Json {
    private Json() {}

    static final Gson CODEC = new GsonBuilder()
            .setStrictness(Strictness.STRICT)
            .setFieldNamingPolicy(FieldNamingPolicy.LOWER_CASE_WITH_UNDERSCORES)
            .registerTypeHierarchyAdapter(WireValue.class, (JsonSerializer<WireValue>)
                    (value, type, context) -> new JsonPrimitive(value.wireName()))
            .registerTypeHierarchyAdapter(WireValue.class, (JsonDeserializer<WireValue>)
                    (value, type, context) -> {
                        for (Object choice : ((Class<?>) type).getEnumConstants()) {
                            if (((WireValue) choice).wireName().equals(value.getAsString())) {
                                return (WireValue) choice;
                            }
                        }
                        throw new JsonParseException("Unknown " + type + " value " + value);
                    })
            .registerTypeAdapter(Instant.class, (JsonDeserializer<Instant>)
                    (value, type, context) -> Instant.parse(value.getAsString()))
            .registerTypeAdapter(Instant.class, (JsonSerializer<Instant>)
                    (value, type, context) -> new JsonPrimitive(value.toString()))
            .registerTypeAdapter(JsonBody.class, (JsonDeserializer<JsonBody>)
                    (value, type, context) -> new JsonBody(value.toString()))
            .registerTypeAdapter(Pad.class, (JsonDeserializer<Pad>) (value, type, context) -> {
                var pad = value.getAsJsonArray();
                return new Pad(pad.get(0).getAsInt(), pad.get(1).getAsInt());
            })
            .registerTypeAdapter(VisitWindow.class, (JsonSerializer<VisitWindow>) (window, type, context) -> {
                var pair = new JsonArray();
                pair.add(window.from());
                pair.add(window.to());
                return pair;
            })
            .registerTypeAdapter(Connector.class, (JsonDeserializer<Connector>) (value, type, context) -> {
                var pair = value.getAsJsonArray();
                return new Connector(context.deserialize(pair.get(0), ConnectorId.class),
                        context.deserialize(pair.get(1), ConnectorStandard.class));
            })
            .registerTypeAdapter(Transition.class, (JsonDeserializer<Transition>) (value, type, context) -> {
                var event = value.getAsJsonObject();
                if (event.size() != 1) throw new JsonParseException("Expected one transition");
                var entry = event.entrySet().iterator().next();
                Transition.Kind kind = context.deserialize(new JsonPrimitive(entry.getKey()), Transition.Kind.class);
                return context.deserialize(entry.getValue(), kind.model());
            })
            .create();

    static JsonElement parse(String json) {
        try {
            var value = CODEC.fromJson(json, JsonElement.class);
            if (value == null || value.isJsonNull()) throw new IllegalArgumentException("Expected JSON data");
            return value;
        } catch (JsonParseException e) {
            throw new IllegalArgumentException("Invalid JSON", e);
        }
    }

    static JsonObject operation(Operation operation) {
        var value = CODEC.toJsonTree(operation).getAsJsonObject();
        value.addProperty("kind", operation.kind().wireName());
        return value;
    }

    static Operation operation(JsonObject value) {
        var kind = CODEC.fromJson(value.get("kind"), Operation.Kind.class);
        return CODEC.fromJson(value, kind.model());
    }

    static JsonObject tag(String name, Object value) {
        Objects.requireNonNull(value, name);
        var object = new JsonObject();
        object.add(name, value instanceof JsonElement json ? json : CODEC.toJsonTree(value));
        return object;
    }
}
