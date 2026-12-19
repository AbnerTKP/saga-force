#!/bin/bash
# O app de verdade num Linux sem monitor: fotografa telas, troca de versão sozinho e abre o AppImage aqui e
# num Fedora, que é a base do Bazzite. Roda no GitHub; nada daqui fala com a produção.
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
na_tela() { xvfb-run -a -s "-screen 0 1280x800x24" "$@"; }

diz "as telas"
cargo build --locked -p saga-force --features foto
app=$PWD/target/debug/saga-force
for tela in entrar casa conversa live; do
  na_tela timeout 90 "$app" --tela $tela --foto "$fotos/$tela.png" || falhou "a foto de $tela"
done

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
# $1: o AppImage; $2: a foto. Abre, espera desenhar, tenta abrir outro e fecha.
export HOME=$(mktemp -d) XDG_CONFIG_HOME= XDG_DATA_HOME=
"$1" & pid=$!
for _ in $(seq 60); do
  sleep 0.5
  kill -0 $pid 2>/dev/null || { wait $pid; echo "fechou sozinho, com $?"; exit 1; }
  import -silent -window root "$2" && [ "$(identify -format %k "$2")" -gt 50 ] && break
done
cores=$(identify -format %k "$2")
echo "desenhou $cores cores"
[ "$cores" -gt 50 ] || { kill $pid; exit 1; }
timeout 10 "$1" || { echo "um segundo não saiu sozinho"; kill $pid; exit 1; }
find "$HOME" -name registro.txt -exec cat {} +
kill $pid
FIM
chmod +x "$t/abrir.sh"
# `unshare -rn` tira a rede: ele tem de abrir assim, e não pode bater na produção.
unshare -rn xvfb-run -a -s "-screen 0 1280x800x24" "$t/abrir.sh" "$PWD/$appimage" "$fotos/ubuntu.png" ||
  falhou "o AppImage não abriu no Ubuntu"

diz "o AppImage num Fedora"
docker build -q -t fedora-de-mesa - <<'FIM'
FROM fedora:latest
RUN dnf install -qy xorg-x11-server-Xvfb xorg-x11-xauth ImageMagick mesa-vulkan-drivers mesa-libgbm libdrm libva \
  alsa-lib fontconfig libX11 libXext libXfixes libXdamage libXrandr libXcomposite libXtst libX11-xcb libxcb \
  libwayland-client glib2 libv4l google-noto-sans-vf-fonts procps-ng util-linux && dnf clean all -q
FIM
docker run --rm --network none -e ZED_ALLOW_EMULATED_GPU -e APPIMAGE_EXTRACT_AND_RUN=1 \
  -v "$PWD/pacote:/pacote:ro" -v "$fotos:/fotos" -v "$t/abrir.sh:/abrir.sh:ro" fedora-de-mesa \
  bash -c 'cd /tmp && "/$1" --appimage-extract > /dev/null
    ldd squashfs-root/usr/bin/saga-force | grep "not found" && exit 1
    xvfb-run -a -s "-screen 0 1280x800x24" /abrir.sh "/$1" /fotos/fedora.png' _ "$appimage" ||
  falhou "o AppImage não abriu no Fedora"

[ $falhas = 0 ] || { echo "$falhas coisa(s) falharam"; exit 1; }
echo "Tudo certo no Linux."
