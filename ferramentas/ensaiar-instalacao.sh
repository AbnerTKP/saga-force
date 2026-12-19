#!/bin/bash
# Ensaia neste Windows a instalação, a atualização e a saída do app, sem mostrar nada na tela nem tocar no
# que está instalado. Demora porque faz dois pacotes de ensaio, em duas versões. Precisa do Python.
#
#   ferramentas/ensaiar-instalacao.sh            faz os pacotes e ensaia
#   ferramentas/ensaiar-instalacao.sh --de-novo  ensaia com os pacotes já feitos
set -euo pipefail
cd "$(dirname "$0")/.."
aqui=$(pwd -W 2>/dev/null || pwd)

if [ "${1:-}" != --de-novo ]; then
  # Numa cópia do código, porque a versão muda de um pacote para o outro.
  copia=$(mktemp -d)
  trap 'rm -rf "$copia"' EXIT
  git ls-files -co --exclude-standard | tar cf - -T - | tar xf - -C "$copia"
  for v in 1.0.0 1.0.1; do
    (
      cd "$copia"
      sed -i "0,/^version = /s/^version = .*/version = \"$v\"/" Cargo.toml
      cargo update --workspace --offline -q
      CARGO_TARGET_DIR=$aqui/target SAIDA=$aqui/target/ensaio bash ferramentas/empacotar.sh --features foto
    )
  done
fi
cargo build --locked -p central
PYTHONUTF8=1 python ferramentas/ensaiar-instalacao.py
