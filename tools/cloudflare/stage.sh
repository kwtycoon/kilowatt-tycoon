#!/usr/bin/env bash
# Lay out the packaged game for Cloudflare: bash stage.sh TARGET COMMIT
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
target=$(cd "$1" && pwd)
mkdir "$target/cloudflare" "$target/cloudflare/site" "$target/cloudflare/large"
cd "$target/cloudflare/site"
tar -xzf "$target/kwt-game-web.tar.gz"

# Static assets stop at 25 MiB each. The Worker serves a larger file from its
# .gz copy. Where that is too large as well, ?quality=full gets the usual model.
find . -type f -size +26214400c -print | while IFS= read -r file; do
  file=${file#./}
  mkdir -p "../large/$(dirname "$file")"
  mv "$file" "../large/$file"
  if [[ $file == *.gz ]]; then cp "${file#full/}" "$file"; fi
done

# Only this site has a leaderboard. Other copies of the build stay offline.
grep -q '<section id="game-launch"' index.html
sed 's|<section id="game-launch"|& data-leaderboard="/api/leaderboard"|' index.html > index.tmp
mv index.tmp index.html
cp "$here/_headers" .
echo "$2" > version.txt
