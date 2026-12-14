#!/bin/sh
# Drive the main game's native 3D renderer and simulation in a hidden window.
# Requires the same graphics support as cargo v2, including on build machines.
set -eu
cd "$(dirname "$0")/../.."
if [ "$#" -eq 0 ]; then
    set -- operators host mallard onboarding guided menus smoke traffic wear service jam management upgrades lighting parking cast incidents hero sites open-days fleet fleet-fast bays marina connectors
fi
for stage do
    case "$stage" in
        operators|host|mallard|onboarding|guided|menus|smoke|traffic|management|upgrades|lighting|parking|cast|incidents|hero|sites|wear|service|jam|connectors|open-days|fleet|fleet-fast|marina|bays) ;;
        *) printf 'Unknown native playtest "%s"\n' "$stage" >&2; exit 2 ;;
    esac
done

cargo build --locked --features v2 --bin kilowatt_tycoon
game="${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon"
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
unset KW_TOUR_FRAMES
logs=v2/captures/checks
mkdir -p "$logs"
fatal='panicked at|wind-down force-ended|stuck .*forcing exit|ERROR bevy_(render|pbr|asset)|failed to process shader'
for stage do
    log="$logs/$stage.log"
    echo "Running $stage"
    flag="--verify-$stage"
    if [ "$stage" = fleet-fast ]; then flag=--verify-fleet; export KW_FLEET_FAST=1; fi
    if [ "$stage" = fleet ]; then unset KW_FLEET_FAST; fi
    if [ "$stage" = smoke ]; then flag=""; fi
    if [ "$stage" = guided ]; then set -- --verify-onboarding --guided; else set -- ${flag:+"$flag"}; fi
    if ! "$game" --3d --verify-3d "$@" >"$log" 2>&1 ||
        ! grep -q '^Verified' "$log" ||
        grep -Eq "$fatal" "$log"; then
        printf 'Native check failed in %s. See %s\n' "$stage" "$log" >&2
        grep -m 1 -C 4 -E "$fatal" "$log" >&2 ||
            tail -n 20 "$log" >&2
        exit 1
    fi
    awk '/^Verified|^Day [0-9]+ (settled|.*demand rolls)| window dispatch / && !printed[$0]++' "$log"
done
