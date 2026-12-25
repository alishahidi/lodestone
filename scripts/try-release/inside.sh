#!/usr/bin/env bash
# The part of try-release.sh that runs as root in the container. The AppImage is tried as a normal user.
set -euo pipefail
fail() { echo "FAILED: $*" >&2; exit 1; }
step() { echo "== $*"; }

step "A virtual screen, and what every desktop has"
if command -v apt-get > /dev/null; then
  { apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends xvfb xauth dbus-x11 ca-certificates curl; } > /tmp/setup.txt 2>&1 || { tail -20 /tmp/setup.txt; fail "setup"; }
  kind=deb
elif command -v dnf > /dev/null; then
  dnf install -y xorg-x11-server-Xvfb xauth dbus-x11 > /tmp/setup.txt 2>&1 || { tail -20 /tmp/setup.txt; fail "setup"; }
  kind=rpm
else
  pacman -Syu --noconfirm xorg-server-xvfb xorg-xauth dbus gtk3 mesa git > /tmp/setup.txt 2>&1 || { tail -20 /tmp/setup.txt; fail "setup"; }
  kind=appimage
fi

useradd -m tester
data=/home/tester/.local/share
as_user() { su tester -c "$1"; }
as_user "mkdir -p $data/dev.lodestone.app && echo mine > $data/dev.lodestone.app/kept"

# A package needs root, and the AppImage must not have it.
run_install() {
  local api=$1; shift
  if [ "$kind" = appimage ]; then as_user "LODESTONE_API=$api sh /t/install.sh $*"; else LODESTONE_API=$api sh /t/install.sh "$@"; fi > /tmp/install.txt 2>&1 \
    || { tail -20 /tmp/install.txt; fail "install.sh $*"; }
}
said() { grep -qF "$1" /tmp/install.txt || { tail -20 /tmp/install.txt; fail "install.sh did not say: $1"; }; echo "$1"; }
version_is() {
  local have
  case "$kind" in
    deb) have=$(dpkg-query -W -f '${Version}' lodestone) ;;
    rpm) have=$(rpm -q --qf '%{VERSION}' lodestone) ;;
    appimage) return ;; # it has no version to ask for: install.sh compared its sum
  esac
  [ "$have" = "${1/-/\~}" ] || fail "the installed version is $have, not $1"
}

step "Install, update, and update again"
run_install "$OLD_API"; said "Lodestone $OLD is installed."; version_is "$OLD"
run_install "$NEW_API"; said "Lodestone is updated to $NEW."; version_is "$NEW"
run_install "$NEW_API"; said "You already have the newest release, $NEW."

step "The app starts, and gives Claude Code the environment of the user"
mkdir /fake
cat > /fake/claude <<'C'
#!/bin/sh
{ echo "CALL $1"; env | sed 's/^/E:/'; } >> /tmp/claude.txt
case "$1" in --version) echo "2.1.358 (Claude Code)" ;; auth) echo '{"loggedIn":false}' ;; esac
C
chmod +x /fake/claude
if [ "$kind" = appimage ]; then app=$data/lodestone/start; else app=lodestone-app; fi
# "-nolisten local": the container shares the network of the computer, and with it the screens that others opened there.
as_user "PATH=/fake:/usr/local/bin:/usr/bin:/bin MARK=kept LIBGL_ALWAYS_SOFTWARE=1 timeout 60 dbus-run-session -- xvfb-run -a -s '-screen 0 1280x820x24 -nolisten tcp -nolisten local' $app" > /tmp/app.txt 2>&1 &
app_job=$!
for _ in $(seq 50); do grep -qs '^CALL auth' /tmp/claude.txt && break; sleep 1; done
grep -qs '^CALL auth' /tmp/claude.txt || { tail -20 /tmp/app.txt; fail "the app did not ask Claude Code anything"; }
sleep 5
kill -0 "$app_job" 2>/dev/null || { tail -20 /tmp/app.txt; fail "the app closed by itself"; }
grep -q '^E:MARK=kept$' /tmp/claude.txt || fail "the environment of the user did not arrive"
grep -q '^E:PATH=/fake:' /tmp/claude.txt || fail "PATH does not begin as the user's does"
# PWD is only the folder that the app was started from.
if grep -v '^E:\(PWD\|OLDPWD\)=' /tmp/claude.txt | grep -E 'appimage_extracted|/\.mount_|^E:(APPDIR|APPIMAGE|ARGV0|OWD|PYTHONHOME|LD_LIBRARY_PATH|GTK_PATH)='; then
  fail "Claude Code got something of the AppImage"
fi
pkill -x lodestone-app || true
wait "$app_job" || true

step "Remove, and keep the data"
run_install "$NEW_API" --remove; said "Lodestone is removed."
if [ "$kind" = appimage ]; then [ ! -e "$data/lodestone" ] || fail "files of the app are left"; else ! command -v lodestone-app || fail "the app is still there"; fi
[ "$(cat "$data/dev.lodestone.app/kept")" = mine ] || fail "the data of the user is gone"
echo "All good."
