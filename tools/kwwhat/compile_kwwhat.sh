#!/usr/bin/env bash
# Regenerate the browser/CLI SQL from a clean Git revision without writing
# dbt packages, target files or logs into another developer's checkout.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/kwtycoon-kwwhat.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
source_repo="$work/source"
case "${1:-}" in
    --help|-h)
        echo "Usage: $0 [--latest | /path/to/kwwhat]"
        echo "By default, rebuild the pinned REVISION. --latest refreshes it from appspace/kwwhat main."
        exit 0 ;;
    --latest|"")
        ref=$(cat "$here/REVISION")
        if [[ "${1:-}" == --latest ]]; then ref=main; fi
        git init -q "$source_repo"
        git -C "$source_repo" remote add origin https://github.com/appspace/kwwhat.git
        git -C "$source_repo" config remote.origin.promisor true
        git -C "$source_repo" config remote.origin.partialclonefilter blob:none
        git -C "$source_repo" fetch -q --filter=blob:none --depth 1 origin "$ref"
        revision=$(git -C "$source_repo" rev-parse FETCH_HEAD) ;;
    *)
        source_repo=$1
        revision=$(git -C "$source_repo" rev-parse HEAD) ;;
esac

mkdir "$work/project"
git -C "$source_repo" archive "$revision" LICENSE dbt_project.yml packages.yml package-lock.yml \
    models macros seeds tests | tar -x -C "$work/project"
echo "Compiling kwwhat $revision"

if command -v dbt >/dev/null && python3 -c 'import duckdb' 2>/dev/null; then
    bash "$here/build.sh" "$work/project" "$here" "$revision"
else
    image=$(docker build -q -f "$here/Dockerfile.dbt" "$here")
    docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp \
        -v "$work/project:/source" -v "$here:/tools:ro" \
        -v "$root/assets/analytics:/assets/analytics:ro" \
        "$image" bash /tools/build.sh /source /tools "$revision"
fi

cp "$work/project/target/kwwhat.sql" "$root/assets/analytics/kwwhat.sql"
printf '%s\n' "$revision" > "$here/REVISION"
echo "Updated assets/analytics/kwwhat.sql"
