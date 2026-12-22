package com.kwtycoon.contract;

/** The earliest and latest arrival of a technician, in network ticks. */
public record VisitWindow(long from, long to) {
    public VisitWindow {
        if (from < 0 || to < 0) throw new IllegalArgumentException("ticks cannot be negative");
    }
}
