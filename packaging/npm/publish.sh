#!/bin/zsh
# Publishes the `bucca` command that build.sh assembled: the platform packages first, then,
# once npm serves every one of their downloads, the `buccanet` launcher. npm lists a version a
# few minutes before it serves its download, and a launcher installed in that gap would come
# without its binary. npm asks for the account's second factor in the browser. The browser SDK
# (build-sdk.sh) is published on its own, with `npm publish --access public` in dist-sdk, once
# the repositories are public. A package npm already has at this version is skipped, so a run
# stopped halfway, for example by a second factor that timed out, finishes when run again. It
# returns once npm serves the launcher too.
set -euo pipefail
cd "$(dirname "$0")"
VERSION=$(node -p 'require("./dist/buccanet/package.json").version')
platforms=(dist/buccanet-*(/))
publish() {
  local name=${1:t}
  if npm view "$name@$VERSION" version >/dev/null 2>&1; then
    echo "$name $VERSION is already published"
  else
    (cd $1 && npm publish --access public)
  fi
}
for package in $platforms; do
  publish $package
done
# Returns once npm serves the download of a published package.
served() {
  local url="https://registry.npmjs.org/$1/-/$1-$VERSION.tgz"
  until curl -sf -o /dev/null --head "$url"; do
    echo "waiting for npm to serve $1 $VERSION…"
    sleep 15
  done
}
for package in $platforms; do
  served ${package:t}
done
publish dist/buccanet
# What follows a release, such as the MCP Registry, reads the launcher from npm.
served buccanet
