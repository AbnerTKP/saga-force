#!/bin/bash
# O app de verdade num Mac: fotografa telas e abre o .dmg como alguém abriria. Roda no GitHub, com a
# rede bloqueada pelo sistema: nada daqui fala com a produção.
#
#   ferramentas/provar-no-mac.sh <pasta das fotos>
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p "$1"
fotos=$(cd "$1" && pwd)
t=$(mktemp -d)
aberto=
disco=
fim() {
  [ -z "$aberto" ] || kill "$aberto" 2>/dev/null || true
  [ -z "$disco" ] || hdiutil detach -quiet -force "$disco" || true
  rm -rf "$t"
}
trap fim EXIT

falhas=0
diz() { echo "### $*"; }
falhou() { echo "ERRO: $*"; falhas=$((falhas + 1)); }
# O Mac não tem o `timeout`.
ate() { perl -e 'alarm shift; exec @ARGV or die "$!\n"' "$@"; }
# Igual ao passo dos testes, para aproveitar o que ele já compilou.
testar() {
  ate 180 cargo test --locked --workspace --exclude central --features saga-force/foto "$@" -- --ignored --nocapture |
    grep -v "^$\|^running 0\|0 passed; 0 failed"
}

diz "as telas"
cargo build --locked -p saga-force --features foto
for tela in entrar casa conversa live escolher-mac; do
  ate 90 target/debug/saga-force --tela $tela --foto "$fotos/$tela.png" || falhou "a foto de $tela"
done
python3 ferramentas/tem-texto.py "$fotos"/{casa,conversa}.png || falhou "as telas saíram sem texto"

diz "a captura da tela"
testar --lib a_tela_chega || falhou "a captura da tela"
testar --lib cada_fonte_tem_miniatura || falhou "a miniatura"

diz "o som do computador"
testar --lib o_que_o_force_toca || falhou "o som do computador"

diz "a licença da câmera e do microfone"
testar --lib o_macos_responde || falhou "a licença"

diz "o copiado e o ícone de um programa"
testar --bins computador || falhou "o copiado ou o ícone"

diz "o .dmg"
sem_rede='(version 1)(allow default)(deny network-outbound (remote ip "*:*"))'
if sandbox-exec -p "$sem_rede" curl -sm 10 -o /dev/null https://example.com; then
  falhou "a rede não se bloqueou, e assim o app não se abre"
  exit 1
fi
disco=$t/disco
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$disco" pacote/*/SAGA-FORCE-*.dmg
codesign --verify --strict --verbose=2 "$disco/SAGA FORCE.app" || falhou "a assinatura"
otool -L "$disco/SAGA FORCE.app/Contents/MacOS/saga-force" | grep -v "/System/\|/usr/lib/\|:$" && falhou "precisa de uma biblioteca que o Mac dos outros não tem"
mkdir "$t/casa"
abrir() { HOME="$t/casa" exec sandbox-exec -p "$sem_rede" "$disco/SAGA FORCE.app/Contents/MacOS/saga-force"; }
abrir & aberto=$!
for _ in $(seq 20); do
  sleep 1
  kill -0 $aberto 2>/dev/null || break
done
if kill -0 $aberto 2>/dev/null; then
  echo "aberto há 20 segundos"
  screencapture -x "$fotos/mac.png" || falhou "a foto do monitor"
  ate 90 swift ferramentas/mexer-na-faixa.swift $aberto || falhou "a faixa não move a janela"
  screencapture -x "$fotos/mac-depois.png" || true
  ate 90 swift ferramentas/apertar-o-x.swift $aberto || falhou "o X no Mac"
  abrir & segundo=$!
  sleep 5
  if kill -0 $segundo 2>/dev/null; then
    falhou "um segundo não saiu sozinho"
    kill $segundo
  fi
else
  aberto=
  falhou "o app fechou sozinho"
fi
find "$t/casa" -name registro.txt -exec cat {} + | tee "$t/registro.txt"
grep -q "no text will be rendered" "$t/registro.txt" && falhou "o app do .dmg não desenha texto"

[ $falhas = 0 ] || { echo "$falhas coisa(s) falharam"; exit 1; }
echo "Tudo certo no Mac."
