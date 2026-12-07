#!/usr/bin/env bash
# Joins files uploaded in small parts on the upload-parts branch (the MCP tunnel limits request size),
# checks each file's SHA-256 and commits it here. Does nothing when there is nothing new.
set -euo pipefail
git fetch --no-tags --depth=1 origin upload-parts || { echo "No upload-parts branch"; exit 0; }
tmp=$(mktemp -d)
git archive FETCH_HEAD parts | tar -x -C "$tmp"
[ -f "$tmp/parts/manifest.txt" ] || { echo "No manifest"; exit 0; }
paths=()
while read -r sha path; do
  [ -n "$sha" ] || continue
  safe=$(echo "$path" | tr '/' '_')
  cat $(ls "$tmp/parts/$safe".part* | sort) > "$tmp/out"
  echo "$sha  $tmp/out" | sha256sum -c -
  mkdir -p "$(dirname "$path")"
  cp "$tmp/out" "$path"
  git add -- "$path"
  paths+=("$path")
done < "$tmp/parts/manifest.txt"
if git diff --cached --quiet; then echo "Already assembled"; exit 0; fi
# Another run may have committed the same files already: then just build them.
git fetch --no-tags --depth=1 origin "$GITHUB_REF_NAME"
if git diff --quiet FETCH_HEAD -- "${paths[@]}"; then echo "Branch already has these files"; exit 0; fi
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" commit -m "Support Zapret 2.0.0: winws2.exe and Lua strategies (assembled from parts)"
git push origin "HEAD:$GITHUB_REF_NAME"
