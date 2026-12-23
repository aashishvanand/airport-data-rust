#!/usr/bin/env bash
# Prints the CHANGELOG.md section of a version, without its heading. Fails if there is none.
# Usage: scripts/release_notes.sh 1.2.0
set -euo pipefail

notes=$(awk -v heading="## [$1]" '
    index($0, "## [") == 1 { found = index($0, heading) == 1; next }
    found' "$(dirname "$0")/../CHANGELOG.md")
if [[ -z "${notes//[[:space:]]/}" ]]; then
    echo "CHANGELOG.md has no notes for version $1" >&2
    exit 1
fi
printf '%s\n' "$notes"
