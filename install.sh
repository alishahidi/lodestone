#!/bin/sh
# Installs, updates or removes Lodestone on Linux.
#
#   curl -fsSL https://raw.githubusercontent.com/alishahidi/lodestone/main/install.sh | sh
#
#   sh install.sh                install, or update to the newest release (an alpha, while there is no final one)
#   sh install.sh --appimage     the same, for your user only and without root
#   sh install.sh --remove       remove Lodestone, and keep your data
#
# It takes the package that fits your system: the .deb with apt, the .rpm with dnf or zypper. Those need root, so it asks
# sudo, and says so before. Everywhere else it takes the AppImage, and writes only this (~/.local/share is
# $XDG_DATA_HOME, if you have set that):
#
#   ~/.local/share/lodestone/Lodestone.AppImage     the app
#   ~/.local/share/lodestone/start                  starts it, also on a system without FUSE
#   ~/.local/share/applications/lodestone-appimage.desktop                  the menu entry
#   ~/.local/share/icons/hicolor/scalable/apps/lodestone-appimage.svg       its icon, sharp in every size
#
# Every download is compared with its SHA-256 sum before anything is installed. An update keeps the kind that you have.
# Your projects, and the data of the app in ~/.local/share/dev.lodestone.app, are never touched.
set -eu

REPO="${LODESTONE_REPO:-alishahidi/lodestone}"
LINE="curl -fsSL https://raw.githubusercontent.com/$REPO/main/install.sh | sh"

say() { printf '%s\n' "$*"; }
stop() { printf 'Error: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }
need() { has "$1" || stop "$1 is missing. Install it and try again."; }

# Asks GitHub for $1, writes the answer to $2 and says the status, such as 200 or 404.
ask() {
  get_plain -sS -w '%{http_code}' -H 'Accept: application/vnd.github+json' "${LODESTONE_API:-https://api.github.com}/repos/$REPO/$1" -o "$2"
}

# Only https, except in a test with a server of your own.
get_plain() {
  if [ -n "${LODESTONE_API:-}" ]; then curl -L --retry 2 "$@"; else curl -L --retry 2 --proto '=https' "$@"; fi
}
get() { get_plain -f "$@"; }

is_root() { [ "$(id -u)" -eq 0 ]; }
# The script itself can come through standard input, so no other program may read from there.
as_root() { if is_root; then "$@" </dev/null; else sudo "$@" </dev/null; fi; }

places() {
  [ -n "${HOME:-}" ] || stop "HOME is not set."
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  case "$data" in /*) ;; *) stop "XDG_DATA_HOME must be a full path." ;; esac
  dir="$data/lodestone"
  app="$dir/Lodestone.AppImage"
  start="$dir/start"
  entry="$data/applications/lodestone-appimage.desktop"
  icon="$data/icons/hicolor/scalable/apps/lodestone-appimage.svg"
}

# What fits this system: deb, rpm or appimage. A system that is replaced as a whole, such as Silverblue, takes no package.
fitting() {
  if [ -e /run/ostree-booted ]; then echo appimage
  elif has apt-get && has dpkg-query; then echo deb
  elif has rpm && { has dnf || has zypper; }; then echo rpm
  else echo appimage; fi
}

# The version of the installed package, or nothing.
package_version() {
  case "$system" in
    deb) dpkg-query -W -f '${db:Status-Status} ${Version}' lodestone 2>/dev/null | sed -n 's/^installed //p' ;;
    # When it is not installed, rpm says that where the version would stand.
    rpm) if rpm -q lodestone >/dev/null 2>&1; then rpm -q --qf '%{VERSION}' lodestone; fi ;;
  esac
}

add_package() {
  if [ "$system" = deb ]; then
    # A new system has no lists of packages yet, and old lists name files that are gone.
    as_root apt-get install -y "$1" || { as_root apt-get update && as_root apt-get install -y "$1"; }
  elif has dnf; then
    as_root dnf install -y "$1"
  else
    # The file has no signature of its own. Its sum was compared.
    as_root zypper --non-interactive install --allow-unsigned-rpm "$1"
  fi
}

remove_package() {
  if [ "$system" = deb ]; then as_root apt-get remove -y lodestone
  elif has dnf; then
    # Without this, dnf also takes git away when it came with Lodestone.
    as_root dnf remove -y --setopt=clean_requirements_on_remove=False lodestone
  else as_root zypper --non-interactive remove lodestone; fi
}

has_appimage() { [ -e "$app" ] || [ -e "$start" ] || [ -e "$entry" ] || [ -e "$icon" ]; }
remove_appimage() {
  rm -f "$app" "$start" "$entry" "$icon"
  rmdir "$dir" 2>/dev/null || true
  tell_menu
}

# Some desktops look for new entries only when they are told.
tell_menu() {
  if has update-desktop-database && [ -d "$data/applications" ]; then
    update-desktop-database -q "$data/applications" 2>/dev/null || true
  fi
  if [ -d "$data/icons/hicolor" ]; then touch "$data/icons/hicolor" || true; fi
}

say_sudo() { is_root || say "Root is needed $1, so sudo may ask for your password."; }

remove() {
  removed=
  if [ -n "$(package_version)" ]; then
    say_sudo "to remove the package"
    remove_package || stop "The package could not be removed."
    removed=yes
  fi
  if has_appimage; then remove_appimage; removed=yes; fi
  if [ -z "$removed" ]; then say "There is nothing to remove."; return; fi
  say "Lodestone is removed. Your projects were not touched."
  if [ -d "$data/dev.lodestone.app" ]; then
    say "Its data is still in $data/dev.lodestone.app. Delete that folder if you do not want it any more."
  fi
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
Comment=Runs AI coding agents as a supervised team
Exec="$start"
Icon=lodestone-appimage
StartupWMClass=lodestone-app
Terminal=false
Categories=Development;
EOF
  tell_menu
}

# Finds the newest release, and sets $url, $file, $version, $want (the sum) and $early.
find_release() {
  say "Looking for the newest release"
  early=
  status=$(ask releases/latest "$tmp/release.json") || stop "GitHub could not be asked for the newest release. $kept"
  # GitHub's "latest" leaves out alphas. Without a final release, the newest of all is taken.
  if [ "$status" = 404 ]; then
    status=$(ask 'releases?per_page=30' "$tmp/release.json") || stop "GitHub could not be asked for the newest release. $kept"
    early=yes
  fi
  [ "$status" = 200 ] || stop "The newest release was not found: GitHub answered $status. $kept"
  grep -o '"browser_download_url"[^"]*"[^"]*"' "$tmp/release.json" | sed 's/.*"\([^"]*\)"$/\1/' > "$tmp/urls" || true
  [ -s "$tmp/urls" ] || stop "Lodestone has no release yet. $kept"
  case "$kind" in deb) ending='\.deb' ;; rpm) ending='\.rpm' ;; *) ending='\.AppImage' ;; esac
  url=$(grep -E "$ending\$" "$tmp/urls" | grep -E "($arch)[^/]*$" | head -n 1 || true)
  # The list can hold several releases: the sums must be from the same one.
  sums=$(grep -xF "${url%/*}/SHA256SUMS" "$tmp/urls" | head -n 1 || true)
  [ -n "$url" ] || stop "This release has no $kind file for your computer. $kept"
  [ -n "$sums" ] || stop "This release has no SHA256SUMS file, so a download cannot be checked. $kept"
  file=${url##*/}
  # .../download/v0.1.0-alpha.1/file. Packages write that as 0.1.0~alpha.1, so that 0.1.0 is newer.
  version=${url%/*}
  version=${version##*/}
  version=${version#v}

  get -sS "$sums" -o "$tmp/SHA256SUMS" || stop "The checksums could not be downloaded. $kept"
  want=$(while read -r sum name; do
    [ "${name#\*}" = "$file" ] || continue
    printf '%s' "$sum"
    break
  done < "$tmp/SHA256SUMS")
  [ "${#want}" -eq 64 ] || stop "SHA256SUMS does not name $file, so the download cannot be checked. $kept"
}

download() {
  say "Downloading $file"
  get --progress-bar "$url" -o "$tmp/$file" || stop "The download broke off. $kept"
  [ "$(sha256sum "$tmp/$file" | cut -d ' ' -f 1)" = "$want" ] || stop "The download does not match its SHA-256 sum. $kept"
  say "Its SHA-256 sum is right."
}

install_package() {
  have=$(package_version)
  new=$(printf '%s' "$version" | sed 's/-/~/')
  if [ "$have" = "$new" ]; then
    result="You already have the newest release, $version."
  elif [ -n "$have" ] && [ "$(printf '%s\n%s\n' "$have" "$new" | sort -V | tail -n 1)" = "$have" ]; then
    result="You have $have, and that is newer than the newest release, $version. Nothing was changed."
  else
    download
    # The user "_apt" reads the file too.
    chmod 755 "$tmp"
    chmod 644 "$tmp/$file"
    say_sudo "to install the package"
    add_package "$tmp/$file" || stop "The package could not be installed. $kept To install without root: $LINE -s -- --appimage"
    if [ -n "$have" ]; then result="Lodestone is updated to $version."; else result="Lodestone $version is installed."; fi
  fi
  # Never two of them.
  if has_appimage; then remove_appimage; say "The AppImage that was here before is removed."; fi
}

install_appimage() {
  if [ -e "$app" ] && [ "$(sha256sum "$app" | cut -d ' ' -f 1)" = "$want" ]; then
    result="You already have the newest release, $version."
  else
    if [ -e "$app" ]; then result="Lodestone is updated to $version."; else result="Lodestone $version is installed."; fi
    download
    # The new app takes the place of the old one in one move, so there is always a whole one.
    mkdir -p "$dir"
    if ! cp "$tmp/$file" "$app.new" || ! chmod 755 "$app.new"; then
      rm -f "$app.new"
      stop "The app could not be written to $dir. $kept"
    fi
    mv -f "$app.new" "$app"
  fi
  write_start
  write_menu
  if [ -n "$(package_version)" ]; then
    say_sudo "to remove the package that was here before"
    remove_package || stop "The package that was here before could not be removed, so there are two of Lodestone now."
  fi
}

install() {
  [ "$(uname -s)" = Linux ] || stop "Lodestone works on Linux."
  case "$(uname -m)" in
    x86_64 | amd64) arch='amd64|x86_64' ;;
    aarch64 | arm64) arch='aarch64|arm64' ;;
    *) stop "There is no Lodestone for this processor, $(uname -m)." ;;
  esac
  need curl; need sha256sum; need grep; need sed; need mktemp; need sort
  libc=$(getconf GNU_LIBC_VERSION 2>/dev/null | sed -n 's/^glibc //p')
  if [ -z "$libc" ] || [ "$(printf '2.35\n%s\n' "$libc" | sort -V | head -n 1)" != 2.35 ]; then
    stop "Lodestone needs glibc 2.35 or newer, as in Ubuntu 22.04, Debian 12 and Fedora 36. This system has ${libc:-another C library}."
  fi

  # What was asked for, else what is here already, else what fits.
  kind=$1
  if [ -z "$kind" ]; then
    if [ -n "$(package_version)" ]; then kind=$system
    elif [ -e "$app" ]; then kind=appimage
    else kind=$system; fi
    if [ "$kind" != appimage ] && ! is_root && ! has sudo; then
      say "There is no sudo here, so the AppImage is taken. It needs no root."
      kind=appimage
    fi
  fi
  if [ "$kind" = appimage ] && is_root; then stop "The AppImage is for one user. Run this as your own user, without sudo."; fi

  if [ -e "$app" ] || [ -n "$(package_version)" ]; then kept="The Lodestone that you have was not changed."; else kept="Nothing was installed."; fi
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  trap 'exit 130' INT TERM HUP

  find_release
  if [ "$kind" = appimage ]; then install_appimage; else install_package; fi

  say ""
  say "$result"
  say "Open it from your menu: Lodestone. Update: run the same line again. Remove: $LINE -s -- --remove"
  [ -z "$early" ] || say "This is an early version. Commit or back up your work before you use it on a project."
  has git || say "You still need git."
  has claude || say "You still need Claude Code, signed in with your own account."
}

main() {
  places
  system=$(fitting)
  case "${1:-}" in
    '') install '' ;;
    --appimage) install appimage ;;
    --remove) remove ;;
    *) stop "Unknown option: $1. Use no option to install or update, --appimage, or --remove." ;;
  esac
}

# The only line that does something is the last one. Half a script does nothing.
main "$@"
