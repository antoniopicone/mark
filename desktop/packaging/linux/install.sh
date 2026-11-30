#!/bin/sh
# Installs Mark for the current user from this folder: the binary, its icon and its
# launcher entry. Run it from the folder you unpacked.
set -e
cd "$(dirname "$0")"
install -Dm755 mark "$HOME/.local/bin/mark"
install -Dm644 icons/mark.svg "$HOME/.local/share/icons/hicolor/scalable/apps/mark.svg"
install -Dm644 icons/mark-16.svg "$HOME/.local/share/icons/hicolor/16x16/apps/mark.svg"
install -Dm644 mark.desktop "$HOME/.local/share/applications/mark.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" || true
echo "Installed. Run mark, or open Mark from the app launcher."
echo "If mark is not found, add ~/.local/bin to your PATH."
