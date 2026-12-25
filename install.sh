#!/bin/sh
# Установка локально собранного Veyra Browser для текущего пользователя.
set -eu
root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
bin="$root/target/release/Veyra"
[ -x "$bin" ] || { echo "Сначала выполните cargo build --release" >&2; exit 1; }
prefix="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "$bin" "$HOME/.local/bin/veyra"
install -Dm644 "$root/packaging/linux/veyra.desktop" "$prefix/applications/veyra.desktop"
install -Dm644 "$root/assets/logo.svg" "$prefix/icons/hicolor/scalable/apps/veyra.svg"
echo "Veyra Browser установлен в ~/.local/bin/veyra"
