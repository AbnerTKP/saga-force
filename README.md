# SAGA FORCE

A Saga refeita em Rust, sem navegador dentro: salas de voz e de texto, conversas privadas, perfis e cargos,
call com câmera, live, soundboard e bot de música. Entrou no lugar da Saga antiga em 19 de dezembro de 2026,
com as mesmas contas e mensagens. Os jogos não vieram.

**Para baixar:** [Windows, Mac e Linux](https://github.com/AbnerTKP/saga/releases/latest). Aqui fica só o código.

O que falta provar está no `CLAUDE.md`, e como foi a troca, em `docs/dia-da-troca.md`.

## Rodar

No Windows são precisos o [rustup](https://rustup.rs) e as ferramentas de C++ da Microsoft
(Visual Studio Build Tools 2022, com o SDK do Windows). A versão do Rust vem do
`rust-toolchain.toml`.

```powershell
cargo run
```

```powershell
cargo test
```

Para conferir a tela sem abrir janela nenhuma, o app se desenha escondido e grava um PNG:

```powershell
cargo run --features foto -- --tela call --foto fotos/call.png
```

As telas (`entrar`, `falta-email`, `casa`, `call`, `live`, `flutuante`, `escolher`, `cfg-cargos` e
outras, no fim de `janela.rs` e de `casa.rs`) têm gente inventada e não usam a rede. Com a tela `live`, `--quadros 400` passa uma live de mentira
em 1080p e diz quanto custou desenhar cada quadro; `--largura 792` muda o tamanho dela, e `--parado`
repete o mesmo quadro, para saber quanto do número é da própria medição.

Os gestos também se provam escondidos: `--tela casa --roteiro passos.txt` segue um arquivo de cliques,
teclas e arrastos, e fotografa no meio do caminho. Os passos estão no alto de `roteiro.rs`.

Alguns testes só rodam quando se pede, porque precisam de algo do computador:

```powershell
cargo test --release -p call -- --ignored --nocapture
```

Esse mede a captura da tela (sem guardar imagem) e confere que o som do próprio FORCE não volta na
live, com um tom que ninguém ouve. O próximo sobe o servidor da Saga num banco vazio, numa pasta
temporária:

```powershell
$env:SAGA_LEGACY = "../app-comunicacao/server"; cargo test -p servidor -- --ignored
```

### O servidor

`cargo run -p central` sobe o servidor do FORCE em `./dados`; `LIVEKIT_API_KEY` e `LIVEKIT_API_SECRET`
são obrigatórias, e `ESCUTA=127.0.0.1` evita a pergunta do firewall do Windows. Os testes dele:

```powershell
cargo test -p central
```

Com o Node instalado e a Saga ao lado, dá para conferir que o banco vai e volta entre os dois, e
rodar os testes HTTP da Saga contra o binário em Rust (pouco mais de um minuto):

```powershell
$env:SAGA_LEGACY = (Resolve-Path ../app-comunicacao/server)
cargo test -p central -- --ignored
cargo build -p central
$env:SAGA_CENTRAL = (Resolve-Path target/debug/saga-central.exe)
node --test (Get-ChildItem crates/central/compat/*.test.mjs).FullName
```

Numa versão de desenvolvimento, `SAGA_SERVIDOR` troca o servidor da Saga por outro. Na que se
instala, não.

A primeira compilação passa por centenas de pacotes e baixa o WebRTC pronto. Num computador com pouca memória livre,
`cargo run -j 1` compila um por vez.

## Empacotar

```bash
ferramentas/empacotar.sh
```

Faz o instalador do Windows em `pacote/<versão>/`, na versão que está no `Cargo.toml`. O AppImage e o
`.dmg` saem do GitHub (`.github/workflows/sistemas.yml`), porque cada um só se faz no próprio sistema.
Cada compilação de lá deixa o registro num ramo:

```bash
git fetch origin ci/linux && git show FETCH_HEAD:registro.txt
```

No do Linux vão também as fotos das telas, tiradas por `ferramentas/provar-no-linux.sh`. Elas saem de um
contêiner, porque no Ubuntu 22.04 do GitHub o Vulkan sem placa de vídeo não desenha programa nenhum.

O do Mac só roda no ramo `mac` (`git push origin main:mac`) e nas versões, porque cada minuto dele conta por
dez. No ramo, ele também roda os testes, fotografa as telas e abre o `.dmg` sem rede, com
`ferramentas/provar-no-mac.sh`.

Publicar é outra coisa, e chega a todo mundo: `ferramentas/publicar-servidor.sh` e
`ferramentas/publicar-app.sh`, com o roteiro em `docs/dia-da-troca.md`.

## Pastas

```
crates/nucleo/      o que não precisa de tela, som nem rede: regra, protocolo e tema
crates/servidor/    a conversa do app com o servidor
crates/central/     o servidor do FORCE, que vai tomar o lugar do da Saga
crates/call/        a call: LiveKit, microfone, captura da tela e som do computador
crates/som/         os aparelhos de som, o filtro de ruído, a mistura e os decodificadores
crates/musica/      o bot de música, pelo yt-dlp
crates/app/         a janela (GPUI)
crates/instalador/  como o app entra num Windows, se troca e sai
ferramentas/        empacotar, publicar, e ensaiar a troca e a instalação
```
