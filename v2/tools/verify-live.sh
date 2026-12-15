#!/bin/sh
# Drive the main game's native 3D renderer and simulation in a hidden window.
# Requires the same graphics support as cargo v2, including on build machines.
set -eu
cd "$(dirname "$0")/../.."
if [ "$#" -eq 0 ]; then
    set -- operators host mallard onboarding guided shift menus return smoke traffic wear service garage garage-practice garage-clear garage-ac garage-tech garage-live garage-fatal garage-touch garage-rework garage-fit garage-rack jam jam-tech jam-guard jam-overview jam-close management upgrades lighting parking cast people incidents hero sites open-days fleet fleet-fast bays marina connectors
fi
for stage do
    case "$stage" in
        operators|host|mallard|onboarding|guided|shift|menus|return|smoke|traffic|management|upgrades|lighting|parking|cast|people|incidents|hero|sites|wear|service|garage|garage-practice|garage-clear|garage-ac|garage-tech|garage-live|garage-fatal|garage-touch|garage-rework|garage-fit|garage-rack|jam|jam-tech|jam-guard|jam-overview|jam-close|connectors|open-days|fleet|fleet-fast|marina|marina-rescue|bays) ;;
        *) printf 'Unknown native playtest "%s"\n' "$stage" >&2; exit 2 ;;
    esac
done

cargo build --locked --features v2 --bin kilowatt_tycoon
game="${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon"
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
unset KW_TOUR_FRAMES KW_SAVE_DIR
logs=v2/captures/checks
mkdir -p "$logs"
cleanup_test_slot() {
    for file in "$KW_SAVE_DIR"/.kw-return-probe "$KW_SAVE_DIR"/.expected \
        "$KW_SAVE_DIR"/save.lock "$KW_SAVE_DIR"/kwtycoon.*; do
        if [ -f "$file" ]; then unlink "$file"; fi
    done
    rmdir "$KW_SAVE_DIR"
}
run_stage() (
    if [ "$stage" = return ]; then
        # Both invocations get exactly this disposable slot. Never let an
        # inherited env var point a test at a player's actual company.
        KW_SAVE_DIR=$(mktemp -d "${TMPDIR:-/tmp}/kw-return.XXXXXXXX") || exit 1
        trap cleanup_test_slot EXIT
        : >"$KW_SAVE_DIR/.kw-return-probe" || exit 1
        export KW_SAVE_DIR
        unset KW_NO_SAVE
        "$game" --3d --verify-3d "$@" --open-company &&
            "$game" --3d --verify-3d "$@" --reopen-company
    else
        "$game" --3d --verify-3d "$@"
    fi
)
fatal='panicked at|wind-down force-ended|stuck .*forcing exit|ERROR bevy_(render|pbr|asset)|failed to process shader'
for stage do
    log="$logs/$stage.log"
    echo "Running $stage"
    flag="--verify-$stage"
    if [ "$stage" = fleet-fast ]; then flag=--verify-fleet; export KW_FLEET_FAST=1; fi
    if [ "$stage" = fleet ]; then unset KW_FLEET_FAST; fi
    if [ "$stage" = smoke ]; then flag=""; fi
    if [ "$stage" = guided ]; then set -- --verify-onboarding --guided; else set -- ${flag:+"$flag"}; fi
    if ! run_stage "$@" >"$log" 2>&1 ||
        ! grep -q '^Verified' "$log" ||
        { [ "$stage" = return ] && [ "$(grep -c '^Verified' "$log")" -ne 2 ]; } ||
        grep -Eq "$fatal" "$log"; then
        printf 'Native check failed in %s. See %s\n' "$stage" "$log" >&2
        grep -m 1 -C 4 -E "$fatal" "$log" >&2 ||
            tail -n 20 "$log" >&2
        exit 1
    fi
    awk '/^Verified|^Day [0-9]+ (settled|.*demand rolls)| window dispatch / && !printed[$0]++' "$log"
done
