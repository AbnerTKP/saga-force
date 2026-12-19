#!/bin/bash
# Faz o .dmg, na versão que está no Cargo.toml, em pacote/<versão>/. Roda num Mac com o Xcode. Com
# `--universal`, serve também para os Macs com Intel, e demora o dobro.
#
# Sai sem o certificado da Apple, como a Saga: na primeira vez a pessoa abre por Ajustes do Sistema,
# Privacidade e Segurança, Abrir Mesmo Assim.
set -euo pipefail
cd "$(dirname "$0")/.."

versao=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
saida=$PWD/pacote/$versao
pasta=$(mktemp -d)
trap 'rm -rf "$pasta"' EXIT
app="$pasta/SAGA FORCE.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources" "$saida"

alvos=("$(rustc -vV | sed -n 's/^host: //p')")
[ "${1:-}" = --universal ] && alvos=(aarch64-apple-darwin x86_64-apple-darwin)
prontos=()
for alvo in "${alvos[@]}"; do
  rustup target add "$alvo"
  cargo build --release --locked -p saga-force --target "$alvo"
  prontos+=("${CARGO_TARGET_DIR:-target}/$alvo/release/saga-force")
done
lipo -create "${prontos[@]}" -output "$app/MacOS/saga-force"

icones=$pasta/saga.iconset
mkdir "$icones"
for lado in 16 32 128 256 512; do
  sips -z $lado $lado crates/app/recursos/logo-1024.png --out "$icones/icon_${lado}x$lado.png" >/dev/null
  sips -z $((lado * 2)) $((lado * 2)) crates/app/recursos/logo-1024.png --out "$icones/icon_${lado}x$lado@2x.png" >/dev/null
done
iconutil -c icns "$icones" -o "$app/Resources/saga.icns"

# As frases são as que o macOS mostra ao pedir cada permissão. Sem elas, ele fecha o app na hora.
cat > "$app/Info.plist" <<FIM
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>SAGA FORCE</string>
  <key>CFBundleDisplayName</key><string>SAGA FORCE</string>
  <key>CFBundleIdentifier</key><string>br.com.tkp.sagaforce</string>
  <key>CFBundleExecutable</key><string>saga-force</string>
  <key>CFBundleIconFile</key><string>saga</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$versao</string>
  <key>CFBundleVersion</key><string>$versao</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.social-networking</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Para falar nas salas de voz.</string>
  <key>NSCameraUsageDescription</key><string>Para ligar a webcam.</string>
  <key>NSAudioCaptureUsageDescription</key><string>Para levar o som do que você compartilha junto com a imagem.</string>
</dict></plist>
FIM

# A assinatura sem certificado muda a cada versão, e o macOS esquece a permissão de gravar a tela. Com o
# certificado próprio no chaveiro, MAC_SIGN_IDENTITY diz o nome dele.
codesign --force --sign "${MAC_SIGN_IDENTITY:--}" "$pasta/SAGA FORCE.app"
codesign --verify --strict "$pasta/SAGA FORCE.app"

mkdir "$pasta/dmg"
mv "$pasta/SAGA FORCE.app" "$pasta/dmg/"
ln -s /Applications "$pasta/dmg/Applications"
hdiutil create -quiet -volname "SAGA FORCE" -srcfolder "$pasta/dmg" -format UDZO -ov "$saida/SAGA-FORCE-$versao.dmg"
du -h "$saida/SAGA-FORCE-$versao.dmg"
