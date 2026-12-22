package com.kwtycoon.contract;

import java.util.List;
import java.util.Objects;
import java.util.Optional;

/** The filtered total and an optional query for the following page. */
public record OcpiPage<T>(List<T> items, long total, Optional<OcpiQuery> next) {
    public OcpiPage {
        items = List.copyOf(items);
        Objects.requireNonNull(next, "next");
    }
}
