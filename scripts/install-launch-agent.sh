#!/bin/zsh
set -eu

label="com.jonahclarsen.hug-dev"
script_dir="${0:A:h}"
repo_dir="${script_dir:h}"
pnpm_bin="$(command -v pnpm)"
cargo_bin="$(command -v cargo)"
rustc_bin="$(command -v rustc)"
app_source="$repo_dir/src-tauri/target/debug/bundle/macos/Hug.app"
app_dir="$HOME/Applications"
app_path="$app_dir/Hug.app"
executable="$app_path/Contents/MacOS/hug"
agent_dir="$HOME/Library/LaunchAgents"
log_dir="$HOME/Library/Logs/Hug"
agent_path="$agent_dir/$label.plist"
template="$script_dir/$label.plist.template"
temporary="$(mktemp)"
trap 'rm -f "$temporary"' EXIT

source "$script_dir/dev-signing.sh"
resolve_dev_signing_identity

echo "Building the branded debug app bundle…"
cd "$repo_dir"
heavy pnpm tauri build --debug --bundles app

launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
mkdir -p "$app_dir" "$agent_dir" "$log_dir"
if [[ -n "${HUG_PAIRING_FILE:-}" ]]; then
  config_dir="$HOME/Library/Application Support/com.jonahclarsen.hug"
  mkdir -p "$config_dir"
  install -m 600 "$HUG_PAIRING_FILE" "$config_dir/initial-pairing"
  if [[ -n "${HUG_SYNC_URL:-}" ]]; then
    (umask 077; print -r -- "$HUG_SYNC_URL" > "$config_dir/initial-sync-url")
  fi
fi
/usr/bin/ditto "$app_source" "$app_path"
sign_dev_app "$app_path"

sed \
  -e "s|__EXECUTABLE__|$executable|g" \
  -e "s|__REPO__|$repo_dir|g" \
  -e "s|__PNPM__|$pnpm_bin|g" \
  -e "s|__CARGO__|$cargo_bin|g" \
  -e "s|__RUSTC__|$rustc_bin|g" \
  -e "s|__PATH__|${cargo_bin:h}:${pnpm_bin:h}:/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:/usr/bin:/bin|g" \
  -e "s|__LOG_DIR__|$log_dir|g" \
  "$template" > "$temporary"
plutil -lint "$temporary"

cp "$temporary" "$agent_path"
chmod 600 "$agent_path"
launchctl bootstrap "gui/$(id -u)" "$agent_path"
launchctl enable "gui/$(id -u)/$label"
launchctl kickstart -k "gui/$(id -u)/$label"

echo "Installed and started Hug in live development mode"
