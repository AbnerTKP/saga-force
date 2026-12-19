#!/bin/bash
# Faz o instalador do Windows, na versão que está no Cargo.toml, em pacote/<versão>/.
#
#   ferramentas/empacotar.sh
#
# Não publica nada. Junto do instalador sai o `latest.yml`, que só serve no dia da troca: é por ele
# que a Saga antiga acha a "atualização" e a confere antes de abrir.
set -euo pipefail
cd "$(dirname "$0")/.."

versao=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
alvo=${CARGO_TARGET_DIR:-target}/release
saida=${SAIDA:-pacote}/$versao
nome=SAGA-FORCE-$versao.exe

cargo build --release --locked -p saga-force "$@"
SAGA_FORCE_EXE=$(cygpath -m "$(realpath "$alvo/saga-force.exe")")
export SAGA_FORCE_EXE
cargo build --release --locked -p instalador

mkdir -p "$saida"
cp "$alvo/saga-force-instalador.exe" "$saida/$nome"
cd "$saida"
tamanho=$(stat -c %s "$nome")

# Um instalador sem o programa dentro compila do mesmo jeito. Só o tamanho conta.
dentro=$(stat -c %s "$SAGA_FORCE_EXE")
if [ "$tamanho" -lt $((dentro / 5)) ]; then
  echo "o instalador saiu pequeno demais ($tamanho bytes): o programa não foi dentro" >&2
  exit 1
fi

soma=$(openssl dgst -sha512 -binary "$nome" | openssl base64 -A)
cat > latest.yml <<FIM
version: $versao
files:
  - url: $nome
    sha512: $soma
    size: $tamanho
path: $nome
sha512: $soma
releaseDate: '$(date -u +%Y-%m-%dT%H:%M:%S.000Z)'
FIM
echo "$saida/$nome: $((tamanho / 1024 / 1024)) MB, com $((dentro / 1024 / 1024)) MB dentro"
