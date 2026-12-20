#!/bin/sh
# Installs the vbie agent gateway for this macOS user: a Node runtime if needed, the gateway, and a
# launchd login item that keeps it running on 127.0.0.1. Run the exact command the editor shows:
#   curl -fsSL <editor>/install.sh | VBIE_EDITOR=<editor> sh
# Uninstall: launchctl bootout gui/$(id -u)/vn.vbie.agent-gateway; rm -rf ~/.vbie ~/Library/LaunchAgents/vn.vbie.agent-gateway.plist
set -eu

EDITOR_URL="${VBIE_EDITOR:-}"
PORT="${VBIE_AI_PORT:-8787}"
NODE_VERSION=v24.11.0
DIR="$HOME/.vbie"
LABEL=vn.vbie.agent-gateway
PLIST="$HOME/Library/LaunchAgents/$LABEL.plist"

fail() { echo "vbie: $1" >&2; exit 1; }
[ "$(uname -s)" = Darwin ] || fail "this installer supports macOS only."
echo "$EDITOR_URL" | grep -Eq '^https?://[A-Za-z0-9.-]+(:[0-9]+)?$' || fail "run the command shown in the editor (VBIE_EDITOR is missing or not an origin)."
# Plain http would let anyone on the network swap the gateway, or later act as the trusted editor.
echo "$EDITOR_URL" | grep -Eq '^(https://|http://(localhost|127\.0\.0\.1)(:|$))' || fail "the editor must be served over https."
echo "$PORT" | grep -Eq '^[0-9]{1,5}$' || fail "VBIE_AI_PORT must be a port number."

mkdir -p "$DIR" "$HOME/Library/LaunchAgents"

# Node 20 or later: the user's own, else the official build in ~/.vbie/node.
NODE="$(command -v node || true)"
if [ -z "$NODE" ] || [ "$("$NODE" -p 'Number(process.versions.node.split(".")[0])')" -lt 20 ]; then
  if [ ! -x "$DIR/node/bin/node" ]; then
    ARCH="$(uname -m)"; [ "$ARCH" = x86_64 ] && ARCH=x64
    echo "vbie: downloading Node.js $NODE_VERSION…"
    rm -rf "$DIR/node" "$DIR/node-$NODE_VERSION-darwin-$ARCH"
    curl -fsSL "https://nodejs.org/dist/$NODE_VERSION/node-$NODE_VERSION-darwin-$ARCH.tar.gz" | tar -xz -C "$DIR"
    mv "$DIR/node-$NODE_VERSION-darwin-$ARCH" "$DIR/node"
  fi
  NODE="$DIR/node/bin/node"
fi

echo "vbie: downloading the agent gateway…"
rm -rf "$DIR/gateway.new"
mkdir -p "$DIR/gateway.new"
curl -fsSL "$EDITOR_URL/agent-gateway.tgz" | tar -xz -C "$DIR/gateway.new"
[ -f "$DIR/gateway.new/server.js" ] || fail "the download did not contain the gateway."
rm -rf "$DIR/gateway"
mv "$DIR/gateway.new" "$DIR/gateway"

# The gateway starts claude, codex and agy: give it this shell's PATH plus their usual install folders.
AGENT_PATH="$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
xml() { printf '%s' "$1" | sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g'; }
cat > "$PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key><array><string>$(xml "$NODE")</string><string>$(xml "$DIR/gateway/server.js")</string></array>
  <key>EnvironmentVariables</key><dict>
    <key>VBIE_AI_ORIGIN</key><string>$(xml "$EDITOR_URL")</string>
    <key>VBIE_AI_PORT</key><string>$PORT</string>
    <key>PATH</key><string>$(xml "$AGENT_PATH")</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardErrorPath</key><string>$(xml "$DIR/gateway.log")</string>
</dict>
</plist>
PLIST

launchctl bootout "gui/$(id -u)/$LABEL" 2>/dev/null || true
launchctl bootstrap "gui/$(id -u)" "$PLIST"
echo "vbie: the agent gateway is running on 127.0.0.1:$PORT. Go back to the editor."
