#!/bin/bash
# Entrega uma versão do app a quem usa. Os instaladores têm de estar prontos em pacote/<versão>/.
#
#   ferramentas/publicar-app.sh 1.2.0 "O que mudou, numa frase que um amigo entenda" "Outra coisa"
#
# Em até quinze minutos todo mundo recebe. Não há como desfazer: para voltar atrás, publica-se outra
# versão, maior.
set -euo pipefail
cd "$(dirname "$0")/.."
source ferramentas/vps.sh

versao=${1:?"diga a versão"}
shift
[ $# -gt 0 ] || parar "diga o que mudou"
pacote=pacote/$versao
DADOS=$DA_SAGA/dados/atualizacoes

echo "=== 1. O que vai ==="
[ -f "$pacote/SAGA-FORCE-$versao.exe" ] || parar "falta $pacote/SAGA-FORCE-$versao.exe"
prontos=()
for fim in exe dmg AppImage; do
  if [ -f "$pacote/SAGA-FORCE-$versao.$fim" ]; then
    prontos+=("$pacote/SAGA-FORCE-$versao.$fim")
    ok "SAGA-FORCE-$versao.$fim"
  else
    echo "  ! sem .$fim: quem usa esse sistema fica na versão de antes"
  fi
done

echo "=== 2. Como está o servidor ==="
tem_folga
[ "$falhou" = 0 ] || parar "conserte o que está com ✗"
responde || parar "quem atende não é o servidor do FORCE"

echo "=== 3. Mandando ==="
la "mkdir -p '$DADOS'"
for p in "${prontos[@]}"; do mandar "$p" "$DADOS/$(basename "$p")"; done
ok "chegaram inteiros"

echo "=== 4. Pondo na lista ==="
# Só aqui a versão passa a existir. As frases vão entre aspas, com as de dentro protegidas.
comando="exec -T token saga-central publicar-versao $(printf '%q ' "$versao" "$@")"
do_force "$comando"
vale=$(la "curl -s -m 5 'http://127.0.0.1:3001/atualizacao?sistema=windows'")
case "$vale" in *"\"versao\":\"$versao\""*) ok "o servidor já oferece a $versao" ;; *) parar "o servidor respondeu: $vale" ;; esac
