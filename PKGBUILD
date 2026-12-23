# Maintainer: Anvar <anvar@localhost>
pkgname=system_manager
pkgver=0.1.0
pkgrel=1
pkgdesc="System-level Linux resource, process, storage, and network monitor built with Rust and GTK4"
arch=('x86_64')
license=('MIT')
depends=('gtk4')
optdepends=(
  'iproute2: per-socket TCP traffic statistics'
  'nftables: per-application network speed limiting and blocking'
  'polkit: graphical privilege elevation for network rules'
  'fprintd: Touch ID / fingerprint authentication'
)
install=system_manager.install
options=('!strip' '!debug')

package() {
  install -Dm755 "$startdir/target/release/system_manager" \
    "$pkgdir/usr/bin/system_manager"

  install -Dm644 "$startdir/assets/org.anvar.SystemManager.desktop" \
    "$pkgdir/usr/share/applications/org.anvar.SystemManager.desktop"

  install -Dm644 "$startdir/assets/org.anvar.SystemManager.svg" \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/org.anvar.SystemManager.svg"

  install -Dm644 "$startdir/assets/fonts/SpaceGrotesk.ttf" \
    "$pkgdir/usr/share/fonts/system-manager/SpaceGrotesk.ttf"

  install -Dm644 "$startdir/assets/fonts/remixicon.ttf" \
    "$pkgdir/usr/share/fonts/system-manager/remixicon.ttf"
}
