#!/bin/sh
# Drive the main game's native 3D renderer and simulation in a hidden window.
# Requires the same graphics support as cargo v2, including on build machines.
set -eu
cd "$(dirname "$0")/../.."
quick=false
logs_only=false
while [ "$#" -gt 0 ]; do
    case "$1" in
        --quick) quick=true ;;
        --logs-only) logs_only=true ;;
        *) break ;;
    esac
    shift
done
# Each stage is listed once. Keep the standard tour short enough to run
# without repeating every cabinet size and operator combination.
standard='operators host mallard onboarding guided shift maintenance booked menus notices return smoke
traffic wear service garage garage-practice garage-hire garage-rates garage-clear
garage-flow garage-ac garage-tech garage-live garage-fatal garage-touch
garage-rework garage-fit garage-rack jam jam-tech jam-guard jam-overview jam-close
management upgrades lighting parking cast moods people incidents hero navigation preopen
sites open-days fleet fleet-fast bays panels marina connectors dirtworks frostpeak frostpeak-takeoff frostpeak-film'
variants='moods-road moods-snow moods-quarry moods-water
parts-cart garage-cart garage-canopy garage-canopy-ac garage-canopy-tech garage-rates-ant
garage-rates-mallard garage-exit garage-filter garage-50 garage-100 garage-150
garage-350 garage-350-touch marina-rescue'
if [ "$#" -eq 0 ]; then
    set -- $standard
elif [ "$#" -eq 1 ]; then
    case "$1" in
        --list) printf '%s\n' $standard $variants; exit 0 ;;
        --all) set -- $standard $variants ;;
    esac
fi
for stage do
    known=false
    for name in $standard $variants; do
        if [ "$stage" = "$name" ]; then
            known=true
            break
        fi
    done
    if [ "$known" = false ]; then
        printf 'Unknown native playtest "%s"\n' "$stage" >&2
        exit 2
    fi
done

build_game() {
    cargo build --locked --features v2 --bin kilowatt_tycoon "$@"
}
if [ "$quick" = true ]; then
    build_game --config .cargo/v2-fast.toml
else
    build_game
fi
game="${CARGO_TARGET_DIR:-target}/debug/kilowatt_tycoon"
export BEVY_ASSET_ROOT="$PWD" CARGO_MANIFEST_DIR="$PWD" RUST_LOG="${RUST_LOG:-warn}"
unset KW_TOUR_FRAMES KW_FROSTPEAK_FRAMES KW_SAVE_DIR
output=${KW_VERIFY_DIR:-}
logs=${output:-v2/captures}/checks
mkdir -p "$logs"
cleanup_test_slot() {
    for file in "$KW_SAVE_DIR"/.kw-return-probe "$KW_SAVE_DIR"/.expected \
        "$KW_SAVE_DIR"/save.lock "$KW_SAVE_DIR"/kwtycoon.*; do
        if [ -f "$file" ]; then unlink "$file"; fi
    done
    rmdir "$KW_SAVE_DIR"
}
run_stage() (
    # Several scenarios use the same screenshot names. A separate folder
    # per stage preserves them all when collecting a full run.
    if [ -n "$output" ]; then
        export KW_VERIFY_DIR="$output/$stage"
    fi
    if [ "$stage" = fleet-fast ]; then
        export KW_FLEET_FAST=1
    else
        unset KW_FLEET_FAST
    fi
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
# An invalid Bevy system parameter skips that system even when the rest
# of the scenario runs to completion and prints its verification marker.
fatal='panicked at|Encountered an error in system|wind-down force-ended|stuck .*forcing exit|ERROR bevy_(render|pbr|asset)|failed to process shader|Cannot save screenshot'
for stage do
    log="$logs/$stage.log"
    echo "Running $stage"
    flag="--verify-$stage"
    if [ "$stage" = fleet-fast ]; then flag=--verify-fleet; fi
    if [ "$stage" = smoke ]; then flag=""; fi
    if [ "$stage" = guided ]; then set -- --verify-onboarding --guided; else set -- ${flag:+"$flag"}; fi
    case "$stage" in
        navigation) set -- --verify-navigation "--hero=${KW_HERO:-doc}" --mute ;;
        preopen) set -- --verify-panels --verify-marina --verify-preopen "--hero=${KW_HERO:-ant}" --mute ;;
        garage-exit) set -- --verify-panels --verify-marina --hero=ant --mute ;;
        garage-rates) set -- --verify-garage-practice --dc=350 --rates --mute ;;
        garage-rates-ant|garage-rates-mallard)
            set -- --verify-garage-practice --dc=350 --rates "--hero=${stage#garage-rates-}" --mute ;;
        garage-canopy-ac) set -- --verify-garage-canopy --verify-garage-ac --mute ;;
        garage-canopy-tech) set -- --verify-garage-canopy --verify-garage-tech --mute ;;
        garage-hire) set -- --verify-garage-practice --dc=350 --delegate --mute ;;
        garage-filter) set -- --verify-garage-practice --dc=350 --task=filter --mute ;;
        garage-350-touch) set -- --verify-garage-rack --verify-garage-touch --dc=350 --mute ;;
        garage-50|garage-100|garage-150|garage-350) set -- --verify-garage-rack "--dc=${stage#garage-}" --mute ;;
    esac
    if [ "$logs_only" = true ]; then set -- "$@" --verify-logs-only; fi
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
