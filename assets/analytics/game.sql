-- Adapt the game's flat exports to kwwhat's four raw tables. Use explicit
-- columns so a single row, a missing response action or a numeric-looking ID
-- cannot change DuckDB's input types. Never rewrite JSON quotes or driver tags.
CREATE SCHEMA IF NOT EXISTS raw;

CREATE OR REPLACE TABLE raw.ocpp_logs AS
SELECT timestamp, id, action, msg
FROM read_csv('ocpp_messages.csv', header = true, auto_detect = false, quote = '"', escape = '"',
    columns = {'timestamp':'VARCHAR', 'id':'VARCHAR', 'action':'VARCHAR', 'msg':'VARCHAR'})
WHERE try_cast(timestamp AS TIMESTAMP) IS NOT NULL AND id IS NOT NULL
  AND json_valid(msg) AND starts_with(trim(msg), '[');

-- Before ratings were recorded in the registry the model was already
-- present in BootNotification, for example AC-L2-11.5kW. Leave unknown
-- ratings null rather than inventing a capacity.
CREATE OR REPLACE TABLE equipment AS
WITH registry AS (
    SELECT *, try_cast(commissioned_ts AS TIMESTAMP) AS installed,
           try_cast(decommissioned_ts AS TIMESTAMP) AS retired
    FROM read_csv('ocpp_ports.csv', header = true, auto_detect = false, null_padding = true,
        quote = '"', escape = '"',
        columns = {'charge_point_id':'VARCHAR', 'location_id':'VARCHAR', 'port_id':'VARCHAR',
                   'connector_id':'VARCHAR', 'connector_type':'VARCHAR', 'commissioned_ts':'VARCHAR',
                   'decommissioned_ts':'VARCHAR', 'max_power_kw':'VARCHAR'})
    QUALIFY row_number() OVER (PARTITION BY charge_point_id, port_id, connector_id
                               ORDER BY installed DESC, retired DESC NULLS FIRST) = 1
), observed AS (
    SELECT id, min(timestamp::timestamp) AS first_seen,
           arg_max(json_extract_string(msg, '$[3].chargePointModel'), timestamp)
               FILTER (WHERE action = 'BootNotification') AS model
    FROM raw.ocpp_logs GROUP BY id
), bounds AS (
    SELECT min(timestamp::timestamp) AS first_ts, max(timestamp::timestamp) AS last_ts FROM raw.ocpp_logs
)
SELECT coalesce(charge_point_id, id) AS charge_point_id,
       coalesce(location_id, 'site-' || coalesce(nullif(regexp_extract(id, '^s([0-9]+)-chg_', 1), ''), '1')) AS location_id,
       coalesce(port_id, '1') AS port_id,
       coalesce(connector_id, '1') AS connector_id,
       coalesce(connector_type, CASE WHEN starts_with(model, 'DCFC-') THEN 'CCS1'
                                    WHEN starts_with(model, 'AC-L2-') THEN 'J1772' END) AS connector_type,
       greatest(coalesce(installed, first_seen), first_ts) AS commissioned_ts,
       CASE WHEN retired <= last_ts THEN retired END AS decommissioned_ts,
       coalesce(try_cast(max_power_kw AS DOUBLE),
                try_cast(regexp_extract(model, '([0-9]+[.]?[0-9]*)kW$', 1) AS DOUBLE)) AS max_power_kw
FROM registry FULL JOIN observed ON charge_point_id = id CROSS JOIN bounds
WHERE (retired IS NULL OR retired >= first_ts) AND (installed IS NULL OR installed <= last_ts);

CREATE OR REPLACE TABLE raw.chargers AS
SELECT DISTINCT charge_point_id, location_id, commissioned_ts, decommissioned_ts FROM equipment;
CREATE OR REPLACE TABLE raw.ports AS
SELECT charge_point_id, port_id, max(max_power_kw) AS max_power_kw FROM equipment GROUP BY 1, 2;
CREATE OR REPLACE TABLE raw.connectors AS
SELECT charge_point_id, port_id, connector_id,
       CASE connector_type WHEN 'J1772' THEN 'Type 1' WHEN 'CCS1' THEN 'CCS'
            ELSE connector_type END AS connector_type,
       max_power_kw FROM equipment;
