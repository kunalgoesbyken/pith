#!/bin/sh
set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
  kwin-wayland kwin-common kglobalacceld dbus dbus-x11 at-spi2-core python3 python3-gi gir1.2-gtk-3.0 \
  libegl-mesa0 libgl1-mesa-dri libglx-mesa0 xwayland xauth wayland-utils kde-spectacle imagemagick \
  fonts-dejavu-core libcap2-bin ca-certificates qt6-wayland xkb-data libegl1 libgl1 libgles2 mesa-utils
setcap -r /usr/bin/kwin_wayland || true
useradd --create-home --uid 1000 tester
install -d -m 0777 "$PITH_E2E_SHOTS"
exec setpriv --reuid=1000 --regid=1000 --init-groups env HOME=/home/tester CI=true "PITH_E2E_SHOTS=$PITH_E2E_SHOTS" sh crates/linux/e2e/kde.sh "$@"
