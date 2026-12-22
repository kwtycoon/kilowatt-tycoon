#!/bin/sh
# Prepare a local SDK bundle. No deployment, key generation or key upload.
set -eu
cd "$(dirname "$0")/../.."
key=${1:?Pass the fingerprint of a local GPG signing key}
case "$key" in *[!0-9A-Fa-f]*) echo "Expected a GPG fingerprint" >&2; exit 1;; esac
test "${#key}" -eq 40 || test "${#key}" -eq 64 || { echo "Use a full fingerprint" >&2; exit 1; }

# Include the workspace manifests, generator, Rust guest and embedded maps.
# The Maven sources JARs alone do not contain the inputs to the Wasm build.
set -- Cargo.toml Cargo.lock .cargo crates src examples sdk/java tests/inventory \
  tests/host_contract.rs assets/maps assets/tilesets spec/embedding.schema.json \
  spec/EMBEDDING.md spec/PROTOCOL_SUPPORT.md LICENSE NOTICE.md README.md
revision=$(git rev-parse HEAD)
if [ -n "$(git status --porcelain -- "$@")" ]; then
  echo "Commit the SDK inputs so the signed sources match this checkout" >&2
  exit 1
fi
sdk/java/check.sh -Psign "-Dgpg.keyname=$key"
git diff --quiet "$revision" -- "$@" || { echo "SDK inputs changed during the build" >&2; exit 1; }

mkdir -p target
out=$(mktemp -d "$PWD/target/kwt-java.XXXXXXXX")
gpg --batch --export "$key" > "$out/signer.gpg"
git archive --format=tar.gz --prefix=kwt-java/ -o "$out/kwt-java-$revision-source.tar.gz" "$revision" -- "$@"
count=0
for signature in sdk/java/target/*.pom.asc sdk/java/contract/target/*.asc sdk/java/runtime/target/*.asc; do
  artifact=${signature%.asc}
  gpgv --keyring "$out/signer.gpg" "$signature" "$artifact"
  cp "$artifact" "$signature" "$out/"
  count=$((count+1))
done
test "$count" -eq 9 || { echo "Expected three POMs and six JARs" >&2; exit 1; }
cd "$out"
sha256sum ./*.pom ./*.jar ./*.tar.gz > SHA256SUMS
gpg --local-user "$key" --armor --detach-sign SHA256SUMS
gpgv --keyring "$out/signer.gpg" SHA256SUMS.asc SHA256SUMS
sha256sum -c SHA256SUMS
echo "Verified local bundle in $out"
