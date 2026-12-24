#!/bin/sh
# Installs Lodestone for the current user. It does not need root and does not ask for it.
#
#   sh install.sh             install, or update to the newest release (an alpha, while there is no final one)
#   sh install.sh --remove    remove what this script installed, and nothing else
#
# What it writes, and all it writes (~/.local/share is $XDG_DATA_HOME, if you have set that):
#
#   ~/.local/share/lodestone/Lodestone.AppImage     the app
#   ~/.local/share/lodestone/start                  starts it, also on a system without FUSE
#   ~/.local/share/applications/lodestone-appimage.desktop                  the menu entry
#   ~/.local/share/icons/hicolor/scalable/apps/lodestone-appimage.svg       its icon
#
# There is no command "lodestone" from this script: that name belongs to a helper of the app.
# Your projects, and the data of the app in ~/.local/share/dev.lodestone.app, are never touched.
set -eu

# The build of the site writes the repository here, as owner/name.
REPO="${LODESTONE_REPO:-}"

say() { printf '%s\n' "$*"; }
stop() { printf 'Error: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || stop "$1 is missing. Install it and try again."; }

# Asks GitHub for $1, writes the answer to $2 and says the status, such as 200 or 404.
ask() {
  get_plain -sS -w '%{http_code}' -H 'Accept: application/vnd.github+json' "${LODESTONE_API:-https://api.github.com}/repos/$REPO/$1" -o "$2"
}

# Only https, except in a test with a server of your own.
get_plain() {
  if [ -n "${LODESTONE_API:-}" ]; then curl -L --retry 2 "$@"; else curl -L --retry 2 --proto '=https' "$@"; fi
}
get() { get_plain -f "$@"; }

places() {
  [ "$(id -u)" -ne 0 ] || stop "Run this as your own user, without sudo."
  [ -n "${HOME:-}" ] || stop "HOME is not set."
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  case "$data" in /*) ;; *) stop "XDG_DATA_HOME must be a full path." ;; esac
  dir="$data/lodestone"
  app="$dir/Lodestone.AppImage"
  start="$dir/start"
  entry="$data/applications/lodestone-appimage.desktop"
  icon="$data/icons/hicolor/scalable/apps/lodestone-appimage.svg"
}

remove() {
  if [ ! -e "$app" ] && [ ! -e "$start" ] && [ ! -e "$entry" ] && [ ! -e "$icon" ]; then
    say "There is nothing to remove."
    return
  fi
  rm -f "$app" "$start" "$entry" "$icon"
  rmdir "$dir" 2>/dev/null || true
  say "Lodestone is removed. Your projects and the data of the app were not touched."
}

write_start() {
  cat > "$start.new" <<'EOF'
#!/bin/sh
# An AppImage needs FUSE, and many need its older library too. Without them, the app is unpacked first and then runs.
has_fuse() {
  command -v fusermount3 >/dev/null 2>&1 || command -v fusermount >/dev/null 2>&1 || return 1
  PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -q 'libfuse\.so\.2'
}
has_fuse || export APPIMAGE_EXTRACT_AND_RUN=1
exec "$(dirname "$0")/Lodestone.AppImage" "$@"
EOF
  chmod 755 "$start.new"
  mv -f "$start.new" "$start"
}

write_menu() {
  mkdir -p "${entry%/*}" "${icon%/*}"
  cat > "$icon" <<'EOF'
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96"><rect x="4" y="4" width="88" height="88" rx="20" fill="#1e1d1c" stroke="#4d4b46"/><g transform="translate(18 18) scale(1.25)"><path d="M4 31V24a20 20 0 0 1 40 0v7H32v-7a8 8 0 0 0-16 0v7zM4 34h12v10H4zM32 34h12v10H32z" fill="#eae7df"/><path d="M19 34h10v10H19z" fill="#93b0c9"/></g></svg>
EOF
  cat > "$entry" <<EOF
[Desktop Entry]
Type=Application
Name=Lodestone
Comment=Big work for a team of AI agents
Exec="$start"
Icon=lodestone-appimage
Terminal=false
Categories=Development;
EOF
}

install() {
  [ "$(uname -s)" = Linux ] || stop "Lodestone works on Linux."
  case "$(uname -m)" in
    x86_64 | amd64) arch='amd64|x86_64' ;;
    aarch64 | arm64) arch='aarch64|arm64' ;;
    *) stop "There is no Lodestone for this processor, $(uname -m)." ;;
  esac
  [ -n "$REPO" ] || stop "Lodestone is not released yet. Nothing was installed."
  need curl; need sha256sum; need grep; need sed; need mktemp

  if [ -e "$app" ]; then kept="The Lodestone that you have was not changed."; else kept="Nothing was installed."; fi
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  trap 'exit 130' INT TERM HUP

  say "Looking for the newest release"
  status=$(ask releases/latest "$tmp/release.json") || stop "GitHub could not be asked for the newest release. $kept"
  # GitHub's "latest" leaves out alphas. Without a final release, the newest of all is taken.
  if [ "$status" = 404 ]; then
    status=$(ask 'releases?per_page=30' "$tmp/release.json") || stop "GitHub could not be asked for the newest release. $kept"
    early=yes
  fi
  [ "$status" = 200 ] || stop "The newest release was not found: GitHub answered $status. $kept"
  grep -o '"browser_download_url"[^"]*"[^"]*"' "$tmp/release.json" | sed 's/.*"\([^"]*\)"$/\1/' > "$tmp/urls" || true
  url=$(grep '\.AppImage$' "$tmp/urls" | grep -E "($arch)[^/]*$" | head -n 1 || true)
  # The list can hold several releases: the sums must be from the same one.
  sums=$(grep -xF "${url%/*}/SHA256SUMS" "$tmp/urls" | head -n 1 || true)
  [ -n "$url" ] || stop "This release has no AppImage for your computer. $kept"
  [ -n "$sums" ] || stop "This release has no SHA256SUMS file, so a download cannot be checked. $kept"
  file=${url##*/}

  get -sS "$sums" -o "$tmp/SHA256SUMS" || stop "The checksums could not be downloaded. $kept"
  want=$(while read -r sum name; do
    [ "${name#\*}" = "$file" ] || continue
    printf '%s' "$sum"
    break
  done < "$tmp/SHA256SUMS")
  [ "${#want}" -eq 64 ] || stop "SHA256SUMS does not name $file, so the download cannot be checked. $kept"

  if [ -e "$app" ] && [ "$(sha256sum "$app" | cut -d ' ' -f 1)" = "$want" ]; then
    write_start
    write_menu
    say "You already have the newest release, $file."
    return
  fi

  [ ! -e "$app" ] || updating=yes
  say "Downloading $file"
  get --progress-bar "$url" -o "$tmp/app" || stop "The download broke off. $kept"
  [ "$(sha256sum "$tmp/app" | cut -d ' ' -f 1)" = "$want" ] || stop "The download does not match its SHA-256 sum. $kept"

  # The new app takes the place of the old one in one move, so there is always a whole one.
  mkdir -p "$dir"
  if ! cp "$tmp/app" "$app.new" || ! chmod 755 "$app.new"; then
    rm -f "$app.new"
    stop "The app could not be written to $dir. $kept"
  fi
  mv -f "$app.new" "$app"
  write_start
  write_menu

  if [ -n "${updating:-}" ]; then say "Lodestone is updated. Start it again to use the new one."; else say "Lodestone is installed. Open it from your menu."; fi
  [ -z "${early:-}" ] || say "This version is not final. Commit or back up your work before you use it on a project."
  command -v git >/dev/null 2>&1 || say "You still need git."
  command -v claude >/dev/null 2>&1 || say "You still need Claude Code, signed in with your own account."
}

main() {
  places
  case "${1:-}" in
    '') install ;;
    --remove) remove ;;
    *) stop "Unknown option: $1. Use no option to install or update, or --remove." ;;
  esac
}

# The only line that does something is the last one. Half a script does nothing.
main "$@"
