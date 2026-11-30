#!/bin/sh
# Installs Mark for the current user: the binary, its icon and its app bundle / launcher entry.
set -e
cd "$(dirname "$0")"
cargo build --release

mkdir -p "$HOME/.local/bin"
install -m 755 target/release/mark "$HOME/.local/bin/mark"

if [ "$(uname -s)" = "Darwin" ]; then
  V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
  BUNDLE="target/release/Mark.app"
  rm -rf "$BUNDLE"
  mkdir -p "$BUNDLE/Contents/MacOS" "$BUNDLE/Contents/Resources"
  cp target/release/mark "$BUNDLE/Contents/MacOS/mark"
  if [ -f packaging/macos/mark.icns ]; then
    cp packaging/macos/mark.icns "$BUNDLE/Contents/Resources/mark.icns"
  else
    iconutil -c icns packaging/macos/mark.iconset -o "$BUNDLE/Contents/Resources/mark.icns"
  fi
  sed "s/@VERSION@/$V/g" packaging/macos/Info.plist > "$BUNDLE/Contents/Info.plist"
  codesign --force --deep --sign - "$BUNDLE"

  if [ -w "/Applications" ]; then
    DEST="/Applications/Mark.app"
  else
    mkdir -p "$HOME/Applications"
    DEST="$HOME/Applications/Mark.app"
  fi
  rm -rf "$DEST"
  cp -R "$BUNDLE" "$DEST"
  echo "Installed $DEST and $HOME/.local/bin/mark"
  exit 0
fi

mkdir -p "$HOME/.local/share/icons/hicolor/scalable/apps" \
         "$HOME/.local/share/icons/hicolor/16x16/apps" \
         "$HOME/.local/share/applications"
install -m 644 packaging/mark.svg "$HOME/.local/share/icons/hicolor/scalable/apps/mark.svg"
# Small sizes get their own 16 px drawing.
install -m 644 packaging/mark-16.svg "$HOME/.local/share/icons/hicolor/16x16/apps/mark.svg"
for size in 32 48 64 128 256 512; do
  mkdir -p "$HOME/.local/share/icons/hicolor/${size}x${size}/apps"
  magick -background none -density 600 packaging/mark.svg -resize ${size}x${size} "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/mark.png" 2>/dev/null \
    || install -m 644 packaging/mark.svg "$HOME/.local/share/icons/hicolor/${size}x${size}/apps/mark.svg"
done
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" || true
install -m 644 packaging/mark.desktop "$HOME/.local/share/applications/mark.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" || true
echo "Installed. Run mark, or open Mark from the app launcher."
