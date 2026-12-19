#!/bin/bash
# Deixa o registro de uma compilação do GitHub num ramo só dele, para se ler pelo git:
#
#   git fetch origin ci/linux && git show FETCH_HEAD:registro.txt
#
# As fotos das telas vão junto. Cada vez apaga a anterior: é recado, e não história.
set -euo pipefail
registro=$RUNNER_TEMP/registro.txt
{ echo "$1: $2, no commit $GITHUB_SHA"; tail -c 200000 "$registro" 2>/dev/null || true; } > "$registro.pronto"
entrada() { printf '100644 blob %s\t%s\n' "$(git hash-object -w "$1")" "$2"; }
pasta=$({
  entrada "$registro.pronto" registro.txt
  for foto in "$RUNNER_TEMP"/fotos/*.png; do [ ! -e "$foto" ] || entrada "$foto" "$(basename "$foto")"; done
} | git mktree)
commit=$(git -c user.name="$GITHUB_ACTOR" -c user.email="$GITHUB_ACTOR@users.noreply.github.com" \
  commit-tree "$pasta" -m "ci: $1 terminou em $2")
git push -q -f origin "$commit:refs/heads/ci/$1"
