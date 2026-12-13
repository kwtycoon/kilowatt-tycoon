-- One row per port. Ratios must use summed minutes and summed capacity
-- across ports, including their partial commissioning and retirement days.
CREATE OR REPLACE VIEW kw_ports AS
SELECT p.charger_id AS charger, c.location_id AS site, p.port_id AS port,
       p.max_power_kw::DOUBLE AS kw,
       sum(u.commissioned_minutes)::DOUBLE AS minutes,
       sum(u.uptime_minutes)::DOUBLE AS uptime,
       sum(u.downtime_minutes)::DOUBLE AS downtime,
       (sum(u.commissioned_minutes) * p.max_power_kw / 60)::DOUBLE AS capacity_kwh
FROM int_ports p
JOIN int_chargers c USING (charger_id)
LEFT JOIN fact_uptime_daily u USING (charger_id, port_id)
GROUP BY p.charger_id, c.location_id, p.port_id, p.max_power_kw;

-- In a live snapshot the model can fall back to the end of Preparing
-- while the transaction is still charging. A finished preparation is
-- not a finished transaction. Keep these attempts out of both ratios.
CREATE OR REPLACE VIEW kw_attempts AS
SELECT charge_attempt_id, transaction_id, transaction_stop_reason, is_successful,
       CASE WHEN transaction_id IS NOT NULL THEN transaction_stop_ts IS NOT NULL
            ELSE charge_attempt_stop_ts IS NOT NULL END AS completed
FROM fact_charge_attempts;

-- Follow the charging overview's outcome categories and visit-end dates.
CREATE OR REPLACE VIEW kw_visits AS
SELECT v.location_id AS site, v.first_charger_id AS first_charger,
       v.last_charger_id AS charger, a.transaction_id::VARCHAR AS txn,
       v.id_tag AS driver, epoch_ms(v.visit_start_ts) AS start_ms,
       CASE WHEN a.completed THEN epoch_ms(v.visit_end_ts) END AS end_ms,
       v.charge_attempt_count::INTEGER AS attempts,
       v.total_energy_transferred_kwh::DOUBLE AS kwh,
       coalesce(v.last_error_code, a.transaction_stop_reason) AS reason,
       CASE WHEN v.is_successful IS NULL OR a.completed IS NOT TRUE THEN 'active'
            WHEN NOT v.is_successful THEN 'failed'
            WHEN v.charge_attempt_count = 1 THEN 'first'
            ELSE 'retry' END AS outcome
FROM fact_visits v
LEFT JOIN kw_attempts a ON v.last_charge_attempt_id = a.charge_attempt_id;

-- Each interruption can span several daily rows. Keep the resolved error
-- and the original timestamps for the link back to the OCPP log.
CREATE OR REPLACE VIEW kw_outages AS
SELECT c.location_id AS site, d.charger_id AS charger, d.downtime_type AS type,
       epoch_ms(d.outage_from_ts) AS start_ms, epoch_ms(d.outage_to_ts) AS end_ms,
       sum(d.duration_minutes)::DOUBLE AS minutes,
       coalesce(e.error_code_name, nullif(d.reason, 'UnknownError'),
                f.latest_error_code_name, f.latest_error_code, d.reason) AS reason,
       coalesce(e.description, ocpp.description) AS description
FROM fact_downtime_daily d
JOIN int_chargers c USING (charger_id)
LEFT JOIN dim_error_codes e ON d.latest_error_code_key = e.error_code_key
LEFT JOIN int_faulted_outages f ON d.downtime_type = 'FAULTED'
    AND d.charger_id = f.charger_id AND d.port_id = f.port_id AND d.outage_from_ts = f.from_ts
-- Game-specific vendor codes can be absent from the ChargeX table. In that
-- case use the standard OCPP status, e.g. ReaderFailure, on the same fault.
LEFT JOIN dim_error_codes ocpp ON ocpp.taxonomy = 'ocpp1.6'
    AND ocpp.error_code_name = f.latest_error_code_name
GROUP BY d.outage_id, c.location_id, d.charger_id, d.downtime_type, d.outage_from_ts,
         d.outage_to_ts, d.reason, f.latest_error_code_name, f.latest_error_code,
         e.error_code_name, e.description, ocpp.description;
