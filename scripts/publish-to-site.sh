#!/usr/bin/env bash
# Publishes a directory of static files into a path of the esoltys.dev site
# repo (esoltys/esoltys.github.io, served by GitHub Pages).
#
#   ESOLTYS_IO_DEPLOY_TOKEN=... scripts/publish-to-site.sh <src-dir> <dest-path> <commit-message>
#
# <dest-path> is relative to the site root and is replaced wholesale, so files
# removed from <src-dir> disappear from the site (e.g. luminous/storybook).
#
# Several workflows push to that repo (Storybook, the accessibility report in
# #2643, the Flatpak publish in release.yml), and a shallow clone goes stale as
# soon as another one lands. The push therefore re-bases onto the remote and
# retries instead of failing non-fast-forward. Each caller keeps its own
# concurrency group (a shared group has only one pending slot across workflows
# and would cancel a sibling workflow queued on the same commit); the retry
# handles concurrent pushes.
set -euo pipefail

src="${1:?usage: publish-to-site.sh <src-dir> <dest-path> <commit-message>}"
dest="${2:?missing dest path}"
message="${3:?missing commit message}"
: "${ESOLTYS_IO_DEPLOY_TOKEN:?ESOLTYS_IO_DEPLOY_TOKEN is not set}"

[ -d "$src" ] || { echo "source directory not found: $src" >&2; exit 1; }
case "$dest" in
  "" | /* | *..*) echo "dest must be a relative path without '..': $dest" >&2; exit 1 ;;
esac

site="$(mktemp -d)"
trap 'rm -rf "$site"' EXIT
src="$(cd "$src" && pwd)"

git clone --quiet --depth 1 \
  "https://x-access-token:${ESOLTYS_IO_DEPLOY_TOKEN}@github.com/esoltys/esoltys.github.io.git" "$site"
cd "$site"
git config user.name "luminous-release-bot"
git config user.email "actions@users.noreply.github.com"

# Each attempt starts from the remote's current tip and re-applies the files, so
# a rejected push never needs a conflict resolved.
for attempt in 1 2 3 4 5; do
  git fetch --quiet --depth 1 origin main
  git reset --quiet --hard origin/main
  rm -rf "$dest"
  mkdir -p "$dest"
  cp -a "$src"/. "$dest"/
  git add -A -- "$dest"
  if git diff --cached --quiet; then
    echo "No changes under $dest, skipping push."
    exit 0
  fi
  git commit --quiet -m "$message"
  if git push --quiet origin HEAD:main; then
    echo "Published $dest."
    exit 0
  fi
  echo "Push rejected (attempt $attempt); retrying from the remote's tip."
  sleep $((attempt * 3))
done

echo "Could not push to esoltys.github.io after 5 attempts." >&2
exit 1
