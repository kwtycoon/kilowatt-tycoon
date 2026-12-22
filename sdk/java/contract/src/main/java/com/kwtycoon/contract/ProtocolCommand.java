package com.kwtycoon.contract;

/**
 * A peer request awaiting a host decision. IDs are local to one adapter.
 * Check the authenticated peer and operation scope before allowing it.
 * A decision claims the original request and returns its outcome to the adapter.
 */
public interface ProtocolCommand {
    long id();
    Operation operation();
    CommandOutcome allow();
    CommandOutcome deny();
}
