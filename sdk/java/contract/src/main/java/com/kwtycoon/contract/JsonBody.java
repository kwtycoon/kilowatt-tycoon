package com.kwtycoon.contract;

import java.util.Objects;

/** One protocol-specific JSON document, encoded as text for transport by the host. */
public record JsonBody(String json) {
    public JsonBody {
        Objects.requireNonNull(json, "json");
    }
}
