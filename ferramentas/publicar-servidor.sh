#!/bin/bash
# Põe no ar o servidor do FORCE. O binário de Linux tem de estar pronto em pacote/servidor/saga-central:
# quem o compila é o GitHub, porque a VPS tem um núcleo e cairia com a call de todos junto.
#
#   ferramentas/publicar-servidor.sh --conferir   não muda nada: constrói a imagem e confere uma cópia do banco
#   ferramentas/publicar-servidor.sh              troca o servidor que está no ar por este
#   ferramentas/publicar-servidor.sh --voltar     devolve o servidor da Saga
#
# Na primeira vez é a troca: o da Saga para, o do FORCE entra no lugar, com os mesmos dados. A call de
# quem está falando não cai, porque ela passa pelo LiveKit, e nele ninguém mexe.
set -euo pipefail
cd "$(dirname "$0")/.."
source ferramentas/vps.sh

qual=${1:-}
binario=pacote/servidor/saga-central

da_saga() { la "docker compose -f '$COMPOSE_DA_SAGA' $1"; }

if [ "$qual" = --voltar ]; then
  echo "=== Voltando para o servidor da Saga ==="
  do_force "stop token"
  da_saga "start token"
  a_saga_responde || parar "a Saga não respondeu: veja docker logs server-token-1"
  ok "a Saga está atendendo"
  exit 0
fi
[ -z "$qual" ] || [ "$qual" = --conferir ] || parar "não sei o que é $qual"

echo "=== 1. O que vai ==="
[ -f "$binario" ] || parar "falta $binario: baixe do GitHub (Actions, sistemas, servidor)"
[ "$VPS" = aqui ] || [ "$(head -c 4 "$binario" | tail -c 3)" = ELF ] || parar "$binario não é um programa de Linux"
ok "$(du -h "$binario" | cut -f1) de programa"

echo "=== 2. Como está o servidor ==="
tem_folga
la "test -f '$DA_SAGA/.env' && test -f '$DA_SAGA/dados/cantinho.db'" || erro "não achei o .env e o banco em $DA_SAGA"
[ "$falhou" = 0 ] || parar "conserte o que está com ✗"

echo "=== 3. Construindo a imagem ==="
la "mkdir -p '$DO_FORCE'"
# A que está no ar fica guardada: se a nova não responder, é ela que volta. Pergunta-se ao contêiner, porque
# a última construída pode ser só de um `--conferir`.
no_ar=$(la "docker ps -q --filter label=com.docker.compose.project=saga-force --filter label=com.docker.compose.oneoff=False")
[ -z "$no_ar" ] || la "docker tag \$(docker inspect -f '{{.Image}}' $no_ar) saga-force-token:antes"
mandar crates/central/docker-compose.yml "$DO_FORCE/docker-compose.yml"
mandar crates/central/Dockerfile "$DO_FORCE/Dockerfile"
mandar "$binario" "$DO_FORCE/saga-central"
do_force "build -q token" >/dev/null
ok "construída, com o servidor de sempre ainda no ar"

echo "=== 4. Conferindo uma cópia do banco ==="
# Abre a cópia como vai abrir o de verdade. Uma coluna a menos aparece aqui, e não com todo mundo fora.
do_force "run --rm --no-deps -T token saga-central conferir-banco" || parar "o banco não serve para este servidor"
ok "o banco serve"

if [ "$qual" = --conferir ]; then
  echo "Só conferi. Quem está no ar é o mesmo de antes."
  exit 0
fi

echo "=== 5. Trocando ==="
guarda=$DA_SAGA/guardado-$(date +%Y%m%d-%H%M%S)
primeira=0
[ -z "$(da_saga 'ps -q --status running token')" ] || primeira=1

# Daqui até o novo responder, ninguém é atendido. Nada que falhe no meio pode terminar sem alguém no ar.
trocar() {
  if [ "$primeira" = 1 ]; then da_saga "stop token"; else do_force "stop token"; fi || return 1
  # Com ninguém escrevendo, copiar o arquivo basta, junto com o `-wal` se ele sobrou.
  la "mkdir -p '$guarda' && cp -p '$DA_SAGA'/dados/cantinho.db* '$DA_SAGA/.env' '$guarda/' && chmod -R go= '$guarda'" || return 1
  ok "banco e .env guardados em $guarda"
  do_force "up -d token" && responde
}

if trocar; then
  ok "o servidor do FORCE está atendendo"
  do_force "logs --since 2m token" | grep -E 'Saga em|banco em|pix:' | sed 's/^/  /' || true
  # Das cópias ficam a primeira, que é a do dia da troca, e as cinco últimas.
  la "ls -d '$DA_SAGA'/guardado-* | tail -n +2 | head -n -5 | xargs -r rm -rf"
  exit 0
fi

echo "  ✗ a troca não deu certo. O que o servidor novo disse:" >&2
do_force "logs --tail 20 token" >&2 || true
do_force "stop token" || true
if [ "$primeira" = 1 ]; then
  da_saga "start token"
  a_saga_responde || parar "NINGUÉM ESTÁ ATENDENDO: a Saga também não voltou, veja docker logs server-token-1"
  parar "a Saga voltou ao ar, com os mesmos dados"
elif la "docker image inspect saga-force-token:antes >/dev/null 2>&1"; then
  la "docker tag saga-force-token:antes saga-force-token"
  do_force "up -d token"
  responde || parar "NINGUÉM ESTÁ ATENDENDO: o de antes também não voltou, veja docker logs saga-force-token-1"
  parar "o servidor de antes voltou ao ar"
fi
parar "não há servidor de antes para voltar"
