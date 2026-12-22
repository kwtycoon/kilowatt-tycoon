package com.kwtycoon.contract;

import java.util.List;

/**
 * The trusted, transport-independent view of one network.
 * An adapter keeps its own cursor and maps peer commands to operations.
 * The host owns the clock, peer authorization and game sessions.
 */
public interface Simulator {
    String networkId();

    NetworkClock clock();

    List<InstalledCharger> equipment();

    List<ActiveFault> activeFaults();

    /** The current head of the journal. */
    long eventCursor();

    /**
     * Read events strictly after this cursor. Start at zero for a new company.
     * @throws CursorException if the requested cursor is outside the retained range
     */
    EventBatch eventsSince(long cursor);

    /** A pending response is an acknowledgement. Observe the physical result in the log. */
    CommandOutcome operate(Operation operation);
}
