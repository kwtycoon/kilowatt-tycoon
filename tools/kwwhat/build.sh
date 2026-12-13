#!/usr/bin/env bash
# Run locally in a Python environment or inside Dockerfile.dbt.
set -euo pipefail
cd "$1"
export DBT_PROFILES_DIR="$2/dbt" DBT_SEND_ANONYMOUS_USAGE_STATS=false DBT_USE_COLORS=false
settings=$(cat "$2/dbt/vars.yml")
dbt deps
dbt parse --vars "$settings"
python3 "$2/generate.py" . --prepare-hooks
dbt compile --full-refresh --select 'resource_type:model resource_type:analysis' --vars "$settings"
python3 "$2/generate.py" . "$3" > target/kwwhat.sql
python3 "$2/validate.py" --smoke target/kwwhat.sql
