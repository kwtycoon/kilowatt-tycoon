package com.kwtycoon.contract;

import java.util.Objects;

/**
 * Send the technician again after a failed repair, at the estimate the operator saw.
 * @param visit The exact entry shown. A changed revision or estimate is refused.
 * @param window Null books within the next day.
 */
public record ReturnVisitApproval(ChargerId charger, ReturnVisit visit, VisitWindow window) {
    public ReturnVisitApproval {
        Objects.requireNonNull(charger, "charger");
        Objects.requireNonNull(visit, "visit");
    }

    public ReturnVisitApproval withWindow(VisitWindow value) {
        return new ReturnVisitApproval(charger, visit, value);
    }
}
