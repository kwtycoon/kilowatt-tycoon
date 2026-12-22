#!/bin/sh
# Optional, isolated 1x exercise of a real CSMS. No live endpoint or credentials.
set -eu
cd "$(dirname "$0")"
test -f ../target/station.jar || { echo 'Package the Maven example first' >&2; exit 1; }

COMPOSE_PROJECT_NAME="kwt-java-$(openssl rand -hex 8)"
STEVE_PASSWORD=$(openssl rand -hex 24)
export COMPOSE_PROJECT_NAME STEVE_PASSWORD
trap 'docker compose down --timeout 10' EXIT
docker compose up -d --wait --wait-timeout 120
db() {
  docker compose exec -T db sh -c \
    'MYSQL_PWD="$MARIADB_PASSWORD" mariadb --user=steve --database=stevedb --batch --skip-column-names'
}
db <<'SQL'
INSERT INTO charge_box(charge_box_id) VALUES ('KWT-TEST');
INSERT INTO ocpp_tag(id_tag) VALUES ('KWT-TAG');
SQL
url="ws://$(docker compose port steve 8180)/steve/websocket/CentralSystemService/KWT-TEST"
expected=$(timeout 150 java -cp '../target/lib/*' SteVeCheck.java "$url")

# SteVe must have recorded exactly one closed transaction and real samples.
# At 20 kW a one-second sampling period delivers 5.56 Wh. The stop is rounded.
actual=$(db <<'SQL'
SELECT t.stop_value
FROM transaction t
JOIN connector_meter_value e ON e.transaction_pk=t.transaction_pk
JOIN connector_meter_value p ON p.transaction_pk=t.transaction_pk
WHERE t.id_tag='KWT-TAG' AND t.start_value='0' AND t.stop_value >= 20
AND e.measurand='Energy.Active.Import.Register' AND e.unit='Wh'
AND p.measurand='Power.Active.Import' AND p.unit='W' AND p.value+0=20000
AND (SELECT COUNT(*) FROM transaction)=1
GROUP BY t.transaction_pk, t.stop_value
HAVING MAX(e.value+0) - t.stop_value BETWEEN -6.1 AND 0.5;
SQL
)
if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
  echo "JVM expected [$expected] Wh, SteVe recorded [$actual] Wh" >&2
  exit 1
fi
echo "SteVe matched the Java OCPP station at 20 kW and $actual Wh."
