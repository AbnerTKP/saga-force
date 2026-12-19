#!/bin/bash
# Faz o AppImage, na versão que está no Cargo.toml, em pacote/<versão>/. Roda num Linux com as
# bibliotecas de compilar (ver .github/workflows/sistemas.yml) e com o `appimagetool` no caminho, ou em
# APPIMAGETOOL.
#
# É um arquivo só, que abre em qualquer distribuição, inclusive nas que não deixam instalar nada. Como a
# Saga também sai assim, é trocando um arquivo pelo outro que ela vira o FORCE.
set -euo pipefail
cd "$(dirname "$0")/.."

versao=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
saida=$PWD/pacote/$versao
nome=SAGA-FORCE-$versao.AppImage
pasta=$(mktemp -d)
trap 'rm -rf "$pasta"' EXIT

# O programa procura primeiro as bibliotecas que vão junto.
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-rpath,\$ORIGIN/../lib" \
  cargo build --release --locked -p saga-force "$@"

mkdir -p "$pasta/usr/bin" "$pasta/usr/lib" "$saida"
cp "${CARGO_TARGET_DIR:-target}/release/saga-force" "$pasta/usr/bin/"

# As que faltam em alguma distribuição. As do sistema ficam de fora: a glibc, a placa de vídeo e o som
# são os do computador de quem abre, e levá-los junto é o que faz um AppImage não abrir.
ldd "$pasta/usr/bin/saga-force" | awk '/=> \//{print $3}' |
  grep -E '/lib(xkbcommon|xkbcommon-x11|xcb-xkb|xcb-[a-z]+|X11-xcb)\.so' |
  xargs -r -I{} cp -L {} "$pasta/usr/lib/"

cp crates/app/recursos/logo-256.png "$pasta/saga-force.png"
cat > "$pasta/saga-force.desktop" <<FIM
[Desktop Entry]
Type=Application
Name=SAGA FORCE
Comment=Voz, vídeo e tela entre amigos
Exec=saga-force
Icon=saga-force
Categories=Network;InstantMessaging;
StartupWMClass=saga-force
FIM
ln -s usr/bin/saga-force "$pasta/AppRun"
# O `mktemp` fecha a pasta para os outros usuários, e ela vai assim para dentro do arquivo.
chmod -R a+rX "$pasta"

ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" --no-appstream "$pasta" "$saida/$nome"
cd "$saida"
soma=$(openssl dgst -sha512 -binary "$nome" | openssl base64 -A)
tamanho=$(stat -c %s "$nome")
# Só para o dia da troca, como o `latest.yml` do Windows.
cat > latest-linux.yml <<FIM
version: $versao
files:
  - url: $nome
    sha512: $soma
    size: $tamanho
path: $nome
sha512: $soma
releaseDate: '$(date -u +%Y-%m-%dT%H:%M:%S.000Z)'
FIM
echo "$saida/$nome: $((tamanho / 1024 / 1024)) MB"
