#!/bin/bash
# O app de verdade num Linux sem monitor: fotografa telas, troca de versão sozinho e abre o AppImage aqui,
# num Ubuntu mais novo e num Fedora, que é a base do Bazzite. Roda no GitHub; nada daqui fala com a
# produção.
#
# As fotos saem dos outros dois: no Ubuntu 22.04 do GitHub, o Vulkan sem placa de vídeo não desenha nem o
# `vkcube`.
#
#   ferramentas/provar-no-linux.sh <pasta das fotos>
set -euo pipefail
cd "$(dirname "$0")/.."
fotos=$(realpath -m "$1")
mkdir -p "$fotos"
t=$(mktemp -d)
servidor=
trap '[ -z "$servidor" ] || kill $servidor; rm -rf "$t"' EXIT

# Sem placa de vídeo, quem desenha é o processador.
export ZED_ALLOW_EMULATED_GPU=1
falhas=0
diz() { echo "### $*"; }
falhou() { echo "ERRO: $*"; falhas=$((falhas + 1)); }
# Faz a imagem $1 com a receita que vem pela entrada. Duas vezes, porque um pacote que não baixou não diz
# nada do app.
montar() {
  local receita
  receita=$(cat)
  for _ in 1 2; do
    docker build -t "$1" - <<< "$receita" > "$t/imagem.txt" 2>&1 && return
  done
  tail -25 "$t/imagem.txt"
  df -h / | tail -1
  falhou "a imagem $1"
}
# Sem o `-noreset`, a tela recomeça quando o último programa sai, e o relógio de quem está parado volta a zero.
na_tela() { xvfb-run -a -s "-screen 0 1920x1080x24 -noreset" "$@"; }
# O programa de teste, pronto para rodar num contêiner que não tem Rust.
teste_de() {
  cargo test --locked "$@" --no-run --message-format json 2>/dev/null |
    python3 -c 'import json,sys
for l in sys.stdin:
    if (l.startswith("{") and (e := json.loads(l).get("executable"))): print(e)' | tail -1
}

diz "as telas"
cargo build --locked -p saga-force --features foto
app=$PWD/target/debug/saga-force
montar ubuntu-de-mesa <<'FIM'
FROM ubuntu:24.04
RUN apt-get update -q && apt-get install -yq --no-install-recommends xvfb xauth x11-utils imagemagick mesa-vulkan-drivers \
  libasound2t64 libfontconfig1 libglib2.0-0t64 libgbm1 libdrm2 libva2 libva-drm2 libwayland-client0 libx11-xcb1 \
  libxkbcommon-x11-0 libx11-6 libxext6 libxfixes3 libxdamage1 libxrandr2 libxcomposite1 libxtst6 libxdo3 libv4l-0t64 \
  libvulkan1 fonts-dejavu-core
FIM
# Com `--init`: o `xvfb-run` espera um sinal que o primeiro processo de um contêiner não recebe.
no_ubuntu_novo() {
  timeout -k 10 180 docker run --rm --init --network none -e ZED_ALLOW_EMULATED_GPU -e APPIMAGE_EXTRACT_AND_RUN=1 -v "$app:/app:ro" \
    -v "$PWD/pacote:/pacote:ro" -v "$fotos:/fotos" -v "$t:/t:ro" ubuntu-de-mesa \
    xvfb-run -a -s "-screen 0 1280x800x24" "$@"
}
for tela in entrar casa conversa live; do
  no_ubuntu_novo timeout 90 /app --tela $tela --foto /fotos/$tela.png || falhou "a foto de $tela"
  [ "$(identify -format %k "$fotos/$tela.png")" -gt 50 ] || falhou "a foto de $tela saiu vazia"
done
python3 ferramentas/tem-texto.py "$fotos"/{casa,conversa}.png || falhou "as telas saíram sem texto"

diz "a troca de versão"
# A versão nova é um script que conta que abriu: prova a busca, a conferência, a troca e a reabertura.
mkdir -p "$t/servidor" "$t/ensaio" "$t/lugar"
cp "$app" "$t/lugar/SAGA FORCE.AppImage"
printf '#!/bin/sh\necho "abriu a nova, com: $*" > "%s/abriu.txt"\n' "$t" > "$t/servidor/SAGA-FORCE-99.0.0.AppImage"
python3 - "$t/servidor" "$t/porta" <<'FIM' &
import hashlib, http.server, json, pathlib, sys
pasta, porta = map(pathlib.Path, sys.argv[1:])
novo = next(pasta.iterdir())
dados = novo.read_bytes()
class S(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        corpo = None
        if self.path == '/atualizacao?sistema=linux':
            arquivo = dict(nome=novo.name, tamanho=len(dados), sha256=hashlib.sha256(dados).hexdigest())
            corpo = json.dumps(dict(versao='99.0.0', arquivo=arquivo)).encode()
        elif self.path == '/atualizacao/' + novo.name:
            corpo = dados
        self.send_response(200 if corpo else 404)
        self.send_header('content-length', str(len(corpo or b'')))
        self.end_headers()
        self.wfile.write(corpo or b'')
s = http.server.ThreadingHTTPServer(('127.0.0.1', 0), S)
porta.write_text(str(s.server_port))
s.serve_forever()
FIM
servidor=$!
until [ -s "$t/porta" ]; do sleep 0.1; done
# O `xvfb-run` mata o que sobrou ao sair, e o app novo abre depois do velho fechar: por isso o intervalo.
APPIMAGE="$t/lugar/SAGA FORCE.AppImage" SAGA_FORCE_ENSAIO="$t/ensaio" SAGA_SERVIDOR="http://127.0.0.1:$(cat "$t/porta")" \
  na_tela timeout 60 bash -c '"$APPIMAGE"; sleep 3' || falhou "o app não fechou para se trocar"
cmp "$t/lugar/SAGA FORCE.AppImage" "$t/servidor/SAGA-FORCE-99.0.0.AppImage" || falhou "o arquivo não foi trocado"
cat "$t/abriu.txt" || falhou "a versão nova não abriu"
cat "$t/ensaio/dados/registro.txt" || true

diz "o AppImage neste Ubuntu"
appimage=$(ls pacote/*/SAGA-FORCE-*.AppImage)
cat > "$t/abrir.sh" <<'FIM'
#!/bin/bash
# $1: o AppImage; $2: a foto, ou nada onde ela sairia preta, e aí basta a janela. Abre, tenta abrir outro
# e fecha.
export HOME=$(mktemp -d) XDG_CONFIG_HOME= XDG_DATA_HOME=
"$1" & pid=$!
contar() { find "$HOME" -name registro.txt -exec cat {} +; }
for _ in $(seq 60); do
  sleep 0.5
  kill -0 $pid 2>/dev/null || { wait $pid; echo "fechou sozinho, com $?"; contar; exit 1; }
  if [ -z "$2" ]; then
    xwininfo -name "SAGA FORCE" 2>/dev/null | grep "IsViewable" && abriu=1 && break
  elif import -silent -window root "$2" && [ "$(identify -format %k "$2")" -gt 50 ]; then
    identify -format 'desenhou %k cores\n' "$2"
    abriu=1 && break
  fi
done
contar
[ -n "$abriu" ] || { echo "não abriu em 30 segundos"; kill $pid; exit 1; }
timeout 10 "$1" || { echo "um segundo não saiu sozinho"; kill $pid; exit 1; }
kill $pid
FIM
chmod +x "$t/abrir.sh"
# Sem rede nenhuma: ele tem de abrir assim, e não pode bater na produção. É o root quem a tira, e a conta
# volta a ser a de sempre, porque o AppImage só se monta com ela.
sudo -E unshare -n setpriv --reuid "$(id -u)" --regid "$(id -g)" --init-groups \
  xvfb-run -a -s "-screen 0 1280x800x24" "$t/abrir.sh" "$PWD/$appimage" "" ||
  falhou "o AppImage não abriu no Ubuntu"

diz "o AppImage num Ubuntu novo"
no_ubuntu_novo /t/abrir.sh "/$appimage" /fotos/ubuntu.png || falhou "o AppImage não abriu no Ubuntu novo"

diz "a captura da tela, no X11"
na_tela timeout 120 cargo test --locked -p call --lib a_tela_chega -- --ignored --nocapture || falhou "a captura no X11"

diz "o copiado e quem saiu, no X11"
teste_do_app=$(teste_de -p saga-force --bin saga-force --features foto)
na_tela timeout 60 "$teste_do_app" computador --ignored --nocapture || falhou "o copiado ou quem saiu, no X11"

diz "o AppImage num Fedora"
montar fedora-de-mesa <<'FIM'
FROM fedora:latest
RUN dnf install -qy xorg-x11-server-Xvfb xorg-x11-xauth ImageMagick mesa-vulkan-drivers mesa-libgbm libdrm libva \
  alsa-lib fontconfig libX11 libXext libXfixes libXdamage libXrandr libXcomposite libXtst libX11-xcb libxcb \
  libwayland-client glib2 libv4l google-noto-sans-vf-fonts procps-ng util-linux findutils \
  sway grim dbus-daemon pipewire wireplumber xdg-desktop-portal xdg-desktop-portal-wlr libcap && dnf clean all -q
# Ele pede prioridade ao sistema, e num contêiner isso basta para não abrir.
RUN setcap -r "$(command -v sway)"
FIM
docker run --rm --network none -e ZED_ALLOW_EMULATED_GPU -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -v "$PWD/pacote:/pacote:ro" -v "$fotos:/fotos" -v "$t/abrir.sh:/abrir.sh:ro" fedora-de-mesa \
  bash -c 'cd /tmp && "/$1" --appimage-extract > /dev/null
    ldd squashfs-root/usr/bin/saga-force | grep "not found" && exit 1
    xvfb-run -a -s "-screen 0 1280x800x24" /abrir.sh "/$1" /fotos/fedora.png' _ "$appimage" ||
  falhou "o AppImage não abriu no Fedora"

diz "o Wayland, como no Bazzite"
# Um monitor de mentira e o portal que pergunta o que transmitir, respondendo sozinho.
teste=$(teste_de -p call --lib)
cat > "$t/wayland.sh" <<'FIM'
#!/bin/bash
# $1: o AppImage. Roda dentro de um `dbus-run-session`.
export HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d) XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=sway
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
chmod 700 "$XDG_RUNTIME_DIR"
mkdir -p "$HOME/.config"/{sway,xdg-desktop-portal,xdg-desktop-portal-wlr}
echo 'output HEADLESS-1 mode 1920x1080 bg #335577 solid_color' > "$HOME/.config/sway/config"
printf '[preferred]\ndefault=wlr\n' > "$HOME/.config/xdg-desktop-portal/portals.conf"
printf '[screencast]\noutput_name=HEADLESS-1\nmax_fps=60\nchooser_type=none\n' > "$HOME/.config/xdg-desktop-portal-wlr/config"
sway > /tmp/sway.txt 2>&1 &
for _ in $(seq 100); do
  WAYLAND_DISPLAY=$(cd "$XDG_RUNTIME_DIR" && ls -d wayland-? 2>/dev/null | head -1)
  [ -z "$WAYLAND_DISPLAY" ] || break
  sleep 0.1
done
export WAYLAND_DISPLAY
pipewire > /tmp/pipewire.txt 2>&1 &
sleep 1
wireplumber > /tmp/wireplumber.txt 2>&1 &
/usr/libexec/xdg-desktop-portal-wlr -l INFO > /tmp/portal-wlr.txt 2>&1 &
sleep 1
/usr/libexec/xdg-desktop-portal -v > /tmp/portal.txt 2>&1 &
sleep 2
erro=0
timeout 60 /teste a_tela_chega --ignored --nocapture || { echo "a captura não veio"; erro=1; }
# O teste não traz as bibliotecas que o AppImage traz.
(cd /tmp && "$1" --appimage-extract > /dev/null)
LD_LIBRARY_PATH=/tmp/squashfs-root/usr/lib timeout 60 /teste-do-app computador --ignored --nocapture ||
  { echo "o copiado ou quem saiu não funcionou"; erro=1; }
"$1" > /tmp/app.txt 2>&1 & pid=$!
for _ in $(seq 60); do
  sleep 0.5
  grim /fotos/wayland.png 2>/dev/null && cores=$(identify -format %k /fotos/wayland.png) && [ "$cores" -gt 50 ] && break
done
echo "desenhou ${cores:-nenhuma} cores"
[ "${cores:-0}" -gt 50 ] || { echo "o app não apareceu"; erro=1; }
kill -0 $pid 2>/dev/null && kill $pid
find "$HOME" -name registro.txt -exec cat {} +
[ $erro = 0 ] || for f in sway pipewire wireplumber portal-wlr portal app; do echo "--- $f"; tail -40 /tmp/$f.txt; done
exit $erro
FIM
chmod +x "$t/wayland.sh"
docker run --rm --network none -e ZED_ALLOW_EMULATED_GPU -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -v "$PWD/pacote:/pacote:ro" -v "$fotos:/fotos" -v "$t/wayland.sh:/wayland.sh:ro" -v "$teste:/teste:ro" \
  -v "$teste_do_app:/teste-do-app:ro" fedora-de-mesa \
  timeout 180 dbus-run-session /wayland.sh "/$appimage" || falhou "o Wayland"

[ $falhas = 0 ] || { echo "$falhas coisa(s) falharam"; exit 1; }
echo "Tudo certo no Linux."
