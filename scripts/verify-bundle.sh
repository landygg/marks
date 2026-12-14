#!/usr/bin/env bash
# Checks a built marks.app: the Safari appex is inside, sandboxed and universal; the CLI is inside, for
# the app's architecture, and starts; and all carry the hardened runtime and a valid signature.
# Exits 1 on the first problem.
set -euo pipefail

app="${1:?usage: scripts/verify-bundle.sh <path to marks.app>}"
appex="$app/Contents/PlugIns/marks Safari Extension.appex"
appex_bin="$appex/Contents/MacOS/MarksSafariExtension"
app_bin="$app/Contents/MacOS/marks-desktop"
cli="$app/Contents/MacOS/marks"
# Any flags group naming runtime: flags=0x10000(runtime), or flags=0x10002(adhoc,runtime) when ad-hoc.
RUNTIME_FLAGS='flags=0x[0-9a-f]+\([^)]*runtime'
SANDBOX="com.apple.security.app-sandbox"
ARCHS="x86_64 arm64"

fail() { echo "verify-bundle: $*" >&2; exit 1; }

[[ -d "$appex" ]] || fail "appex missing: $appex"
[[ -f "$cli" && -x "$cli" ]] || fail "CLI missing or not executable: $cli"
# Capture first: grep -q exits early, and the SIGPIPE to codesign fails the pipe under pipefail.
entitlements=$(codesign -d --entitlements - "$appex" 2>/dev/null)
[[ "$entitlements" == *"$SANDBOX"* ]] || fail "appex lacks $SANDBOX"
for target in "$app" "$appex" "$cli"; do
  details=$(codesign -dv "$target" 2>&1)
  [[ "$details" =~ $RUNTIME_FLAGS ]] || fail "no hardened runtime: $target"
done
# The bundle and the appex declare the minimum macOS of tauri.conf.json (written by Tauri and build-appex.sh).
conf="$(dirname "$0")/../apps/desktop/src-tauri/tauri.conf.json"
min_macos=$(sed -n 's/.*"minimumSystemVersion": *"\([0-9.]*\)".*/\1/p' "$conf")
[[ -n "$min_macos" ]] || fail "minimumSystemVersion not found in $conf"
for plist in "$app/Contents/Info.plist" "$appex/Contents/Info.plist"; do
  declared=$(plutil -extract LSMinimumSystemVersion raw "$plist" 2>/dev/null || true)
  [[ "$declared" == "$min_macos" ]] || fail "LSMinimumSystemVersion is '$declared', want '$min_macos': $plist"
done
archs=$(lipo -archs "$appex_bin")
[[ "$archs" == "$ARCHS" ]] || fail "appex archs are '$archs', want '$ARCHS'"
app_archs=$(lipo -archs "$app_bin")
cli_archs=$(lipo -archs "$cli")
[[ "$cli_archs" == "$app_archs" ]] || fail "CLI archs are '$cli_archs', want '$app_archs'"
# Only where it runs natively: the other architecture may have no Rosetta.
if [[ "$cli_archs" == "$(uname -m)" ]]; then
  version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
  cli_version=$("$cli" --version) || fail "the CLI does not start: $cli"
  [[ "$cli_version" == *"$version"* ]] || fail "the CLI says '$cli_version', want $version"
fi
codesign --verify --strict --deep "$app" || fail "codesign --verify --strict --deep failed"
echo "verify-bundle: ok ($app)"
