# O que os scripts de publicar têm em comum. Não se roda sozinho: eles o leem com `source`.
#
# VPS diz em que máquina se mexe. `VPS=aqui` faz tudo neste computador, e é como se ensaia.

VPS=${VPS:-root@76.13.225.79}
# A pasta da Saga, de onde vêm o `.env` e os dados. Nada do que é dela se apaga nem se sobrescreve.
DA_SAGA=${DA_SAGA:-/root/server}
DO_FORCE=${DO_FORCE:-/root/saga-force}
COMPOSE_DA_SAGA=${COMPOSE_DA_SAGA:-$DA_SAGA/docker-compose.ip.yml}

falhou=0
erro() { echo "  ✗ $*" >&2; falhou=1; }
ok() { echo "  ✓ $*"; }
parar() { echo "PAROU: $*" >&2; exit 1; }

la() {
  if [ "$VPS" = aqui ]; then bash -c "$1"; else ssh -o ConnectTimeout=20 "$VPS" "$1"; fi
}

# Manda um arquivo e confere que chegou inteiro. O `scp` já caiu no meio e saiu como se tivesse dado
# certo: quem diz que chegou é a soma dos dois lados. Ele chega com outro nome, e só vira o de verdade
# depois de conferido.
mandar() {
  local de=$1 para=$2 soma la_soma
  if [ "$VPS" = aqui ]; then cp "$de" "$para.chegando"; else scp -q -o ConnectTimeout=20 "$de" "$VPS:$para.chegando"; fi
  soma=$(sha256sum < "$de" | cut -d' ' -f1)
  la_soma=$(la "sha256sum < '$para.chegando'" | cut -d' ' -f1)
  [ "$soma" = "$la_soma" ] || parar "$(basename "$de") não chegou inteiro"
  la "mv '$para.chegando' '$para'"
}

do_force() { la "cd '$DO_FORCE' && DA_SAGA='$DA_SAGA' docker compose $1"; }

# Se a máquina aguenta: ela já travou inteira por falta de memória, sem swap, e aí nem o ssh responde.
tem_folga() {
  local livre swap disco
  livre=$(la "free -m | awk '/^Mem:/{print \$7}'")
  swap=$(la "free -m | awk '/^Swap:/{print \$2}'")
  disco=$(la "df -m / | awk 'NR==2{print \$4}'")
  echo "  memória livre: $livre MB, swap: $swap MB, disco livre: $disco MB"
  [ "${swap:-0}" -ge 512 ] || erro "sem swap: um pico derruba a máquina inteira"
  [ "${livre:-0}" -ge 300 ] || erro "menos de 300 MB de memória livre"
  [ "${disco:-0}" -ge 1024 ] || erro "menos de 1 GB de disco livre"
}

a_saga_responde() {
  for _ in $(seq 1 20); do
    ! la "curl -sf -m 5 http://127.0.0.1:3001/health >/dev/null" || return 0
    sleep 1
  done
  return 1
}

# O servidor responde, e é o do FORCE: o da Saga não conhece esta rota.
responde() {
  local resposta
  for _ in $(seq 1 20); do
    resposta=$(la "curl -s -m 5 'http://127.0.0.1:3001/atualizacao?sistema=windows'" || true)
    case "$resposta" in *'"versao"'*) return 0 ;; esac
    sleep 1
  done
  return 1
}
