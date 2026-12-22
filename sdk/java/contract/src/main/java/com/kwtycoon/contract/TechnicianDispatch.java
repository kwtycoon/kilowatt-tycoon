package com.kwtycoon.contract;

import java.util.Objects;

/**
 * Book the network technician for an open incident.
 * @param incident From the same {@link ActiveFault} as the charger.
 * @param priority 0 to 255. A larger priority goes first. Null uses the default of 1.
 *        Rebooking keeps the original priority.
 * @param window Null books within the next day.
 */
public record TechnicianDispatch(ChargerId charger, long incident, Integer priority, VisitWindow window) {
    public TechnicianDispatch {
        Objects.requireNonNull(charger, "charger");
        if (incident < 0) throw new IllegalArgumentException("incident cannot be negative");
        if (priority != null && (priority < 0 || priority > 255)) {
            throw new IllegalArgumentException("Expected a priority from 0 to 255");
        }
    }

    public TechnicianDispatch(ChargerId charger, long incident) {
        this(charger, incident, null, null);
    }

    public TechnicianDispatch withPriority(int value) {
        return new TechnicianDispatch(charger, incident, value, window);
    }

    public TechnicianDispatch withWindow(VisitWindow value) {
        return new TechnicianDispatch(charger, incident, priority, value);
    }
}
