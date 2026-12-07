#!/usr/bin/env bash
# Joins files uploaded in small parts on the upload-parts branch (the MCP tunnel limits request size),
# checks each file's SHA-256 and commits it here. Does nothing when there is nothing new.
# Parts are read with «git cat-file blob»: raw bytes, no CRLF conversion on Windows runners.
set -euo pipefail
git fetch --no-tags --depth=1 origin upload-parts || { echo "No upload-parts branch"; exit 0; }
ref=$(git rev-parse FETCH_HEAD)
tmp=$(mktemp -d)
git cat-file blob "$ref:parts/manifest.txt" > "$tmp/manifest.txt" 2>/dev/null || { echo "No manifest"; exit 0; }
names=$(git ls-tree --name-only "$ref" parts/)
paths=()
while read -r sha path; do
  [ -n "$sha" ] || continue
  safe=$(echo "$path" | tr '/' '_')
  : > "$tmp/out"
  for part in $(echo "$names" | grep -F "parts/$safe.part" | sort); do
    git cat-file blob "$ref:$part" >> "$tmp/out"
  done
  echo "$sha  $tmp/out" | sha256sum -c -
  mkdir -p "$(dirname "$path")"
  cp "$tmp/out" "$path"
  git add -- "$path"
  paths+=("$path")
done < "$tmp/manifest.txt"
if git diff --cached --quiet; then echo "Already assembled"; exit 0; fi
# Another run may have committed the same files already: then just build them.
git fetch --no-tags --depth=1 origin "$GITHUB_REF_NAME"
if git diff --quiet FETCH_HEAD -- "${paths[@]}"; then echo "Branch already has these files"; exit 0; fi
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" commit -m "Support Zapret 2.0.0: winws2.exe and Lua strategies (assembled from parts)"
git push origin "HEAD:$GITHUB_REF_NAME"
