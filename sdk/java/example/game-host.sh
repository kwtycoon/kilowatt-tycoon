#!/bin/sh
# Private stdin/stdout adapter for examples/connected/native.mjs.
set -eu
cd "$(dirname "$0")"
exec java -cp target/station.jar example.GameHost
