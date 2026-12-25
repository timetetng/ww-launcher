#!/bin/bash
set -euo pipefail

# 从 Cargo.toml 提取版本号
VERSION=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
REPO="timetetng/ww-launcher"

# 下载 release 产物并计算校验和（刚发布时资产可能有短暂延迟，带重试）
URL="https://github.com/$REPO/releases/download/v$VERSION/ww-launcher-v$VERSION-x86_64-linux.tar.gz"
curl --fail --location --silent --show-error --retry 5 --retry-delay 3 "$URL" -o release.tar.gz
SHA256=$(sha256sum release.tar.gz | cut -d ' ' -f 1)
rm -f release.tar.gz

# pkgrel：新上游版本发 tag 时固定为 1；纯打包修正（版本号不变）由
# aur-republish 工作流传入 2、3…，让已装旧 pkgrel 的用户能被 pacman 升级
PKGREL="${PKGREL:-1}"

# 生成 PKGBUILD
cat <<EOF >PKGBUILD
pkgname=ww-launcher-bin
pkgver=$VERSION
pkgrel=$PKGREL
pkgdesc="Wuthering Waves desktop launcher (prebuilt)"
arch=('x86_64')
url="https://github.com/$REPO"
license=('MPL-2.0')
depends=('ww-manager' 'libxcb' 'libxkbcommon' 'libxkbcommon-x11')
provides=('ww-launcher')
conflicts=('ww-launcher')
options=('!debug')
source_x86_64=("\${pkgname}-\${pkgver}.tar.gz::$URL")
sha256sums_x86_64=('$SHA256')

package() {
  install -Dm755 "\${srcdir}/ww-launcher" "\${pkgdir}/usr/bin/ww-launcher"
  install -d "\${pkgdir}/usr/share/ww-launcher"
  cp -r "\${srcdir}/assets" "\${pkgdir}/usr/share/ww-launcher/"
  install -Dm644 "\${srcdir}/ww-launcher.desktop" "\${pkgdir}/usr/share/applications/ww-launcher.desktop"
  for size in 48 64 128 256; do
    install -Dm644 "\${srcdir}/icons/ww-launcher-\${size}.png" \\
      "\${pkgdir}/usr/share/icons/hicolor/\${size}x\${size}/apps/ww-launcher.png"
  done
  install -Dm644 "\${srcdir}/LICENSE" "\${pkgdir}/usr/share/licenses/\${pkgname}/LICENSE"
  install -Dm644 "\${srcdir}/README.md" "\${pkgdir}/usr/share/doc/\${pkgname}/README.md"
}
EOF
