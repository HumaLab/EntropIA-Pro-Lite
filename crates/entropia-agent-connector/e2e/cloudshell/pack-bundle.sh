#!/usr/bin/env bash
# Pack this directory plus the reviewed run-msix-lifecycle.ps1 into one tar.gz for CloudShell upload.
# Line endings are normalized to LF so a Windows checkout cannot break the shell scripts.
#   bash pack-bundle.sh [OUTPUT.tar.gz]
# Prints the archive sha256: compare it with `sha256sum` in CloudShell after the upload.
set -Eeuo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
out=${1:-"$PWD/entropia-gate-bundle.tar.gz"}
[[ -f $here/../run-msix-lifecycle.ps1 ]] || { echo "pack-bundle: run-msix-lifecycle.ps1 not found next to the cloudshell directory" >&2; exit 1; }
stage=$(mktemp -d "${TMPDIR:-/tmp}/gate-pack.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/entropia-gate"
(cd "$here" && tar --exclude='__pycache__' --exclude='SHA256SUMS' -cf - .) | tar -xf - -C "$stage/entropia-gate"
cp "$here/../run-msix-lifecycle.ps1" "$stage/entropia-gate/run-msix-lifecycle.ps1"
find "$stage/entropia-gate" -type f \( -name '*.sh' -o -name '*.py' -o -name '*.ps1' -o -name '*.md' \) -exec sed -i 's/\r$//' {} +
chmod +x "$stage"/entropia-gate/*.sh
(cd "$stage/entropia-gate" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum >SHA256SUMS)
tar -C "$stage" -czf "$out" entropia-gate
echo "packed: $out"
sha256sum "$out"
echo "CloudShell: upload it, then:  tar -xzf $(basename "$out") && cd entropia-gate && sha256sum -c SHA256SUMS && bash check-bundle.sh"
