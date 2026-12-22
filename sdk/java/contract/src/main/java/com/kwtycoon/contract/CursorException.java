package com.kwtycoon.contract;

/** The requested cursor is outside the retained event history. Reconcile before resuming. */
public final class CursorException extends IllegalArgumentException {
    private static final long serialVersionUID = 1L;
    private final CursorError range;

    public CursorException(CursorError range) {
        super("Event cursor " + range.requested() + " outside retained range "
                + range.oldestAvailable() + ".." + range.current());
        this.range = range;
    }

    public CursorError range() {
        return range;
    }
}
