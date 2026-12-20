# O dia da troca

A Saga vira SAGA FORCE para todo mundo no mesmo dia. As contas, as mensagens e os arquivos não saem do
lugar: o servidor novo abre o mesmo banco. O app de cada um se troca sozinho, pela atualização de sempre.

Tudo abaixo mexe na produção ou chega aos amigos, então só se faz com o sim do dono naquele momento.

**Aconteceu em 19/12/2026.** O servidor trocou às 23:51, com 2 segundos sem atender e uma call de cinco pessoas
seguindo sem perda. O Release `v1.0.0` saiu logo depois, primeiro com o Windows. O
ensaio da instalação passou nas partes de 1 a 6 e foi parado antes da 7, porque um terminal piscava na tela dele
no meio de um jogo. O Mac e o Linux entraram no mesmo Release às 23:59. O `.dmg` foi compilado e nunca aberto: a cota do
GitHub acabou naquela hora, e o ramo `mac` ficou esperando por ela.

## Antes

1. **Os pacotes.** Uma tag `v1.0.0` aqui faz o GitHub compilar tudo: em Actions, sistemas, baixe
   `windows`, `linux` e `mac` para `pacote/1.0.0/`, e `servidor` para `pacote/servidor/`.
2. **A Saga não pode se publicar no meio.** No repositório dela, em Actions, desligue o fluxo `release`
   ("Disable workflow"). Uma tag nova lá publicaria o servidor em Node por cima do novo.
3. **Confira sem trocar nada.** Constrói a imagem na VPS e abre uma cópia do banco de verdade. Precisa
   terminar em "o banco serve":

   ```bash
   ferramentas/publicar-servidor.sh --conferir
   ```

   Se ele disser que o banco tem mais migrações do que o servidor conhece, a Saga andou depois daqui:
   traga as migrações dela para o fim de `crates/central/src/migracoes.rs` e recomece.

## Na hora

1. **O servidor.** Ninguém é atendido por uns segundos, e quem está em call continua falando:

   ```bash
   ferramentas/publicar-servidor.sh
   ```

   Se o novo não responder, o script devolve a Saga sozinho. Com ele no ar, abra a Saga de hoje e
   confira: as salas aparecem, as mensagens estão lá e dá para entrar numa call. Só os jogos somem.
2. **O app no servidor**, para as atualizações seguintes e para quem chegar de novo
   (`https://76.13.225.79/baixar` dá o instalador do sistema de quem abre):

   ```bash
   ferramentas/publicar-app.sh 1.0.0 "A Saga agora é o SAGA FORCE: cara nova, e a mesma conta de sempre"
   ```

   Rode com os três instaladores na pasta: uma versão só entra na lista uma vez, e um sistema que faltou
   espera a próxima. O peso foi medido em 19/12/2026 no computador do dono, com os dois na mesma call: 79 MB
   de memória contra 385, e 3,3% de processador contra 6,5.
3. **O app de quem já usa.** No repositório da Saga, crie o Release `v1.0.0` como o mais recente, com o
   `.exe`, o `.AppImage`, o `.dmg`, o `latest.yml` e o `latest-linux.yml`. É isto que chega a todos, e é
   o passo que não tem volta. Em até quinze minutos cada Saga aberta baixa e oferece reiniciar.

O que cada um vê:

| | |
|---|---|
| Windows | a Saga baixa, reinicia e volta como SAGA FORCE, já na conta. A antiga sai sozinha do computador |
| Linux, AppImage | igual, com o arquivo novo no lugar do velho |
| Linux, `.deb` | um aviso com o botão de baixar. O FORCE sai só em AppImage |
| Mac | um aviso com o botão de baixar; a pessoa arrasta para Aplicativos |
| Microsoft Store | nada muda: a Saga de lá não se atualiza por aqui, e continua funcionando, sem os jogos |

## Voltar atrás

- **O servidor:** `ferramentas/publicar-servidor.sh --voltar`. O que foi escrito no novo continua lá,
  porque o banco é o mesmo. O SAGA FORCE também fala com o servidor da Saga.
- **O banco:** a cópia de antes da troca fica em `/root/server/guardado-<data>`, e é a única que os
  scripts nunca apagam.
- **O app:** quem já virou FORCE não volta sozinho. O instalador da Saga continua no Release `v0.83.2`.

## Depois

Uma semana sem susto, e então: apagar o contêiner parado da Saga na VPS, e trocar o `README.md` dela pelo
endereço de baixar o FORCE.

## O que já foi ensaiado

`ferramentas/ensaiar-instalacao.sh` faz o lado de quem usa, num Windows e sem mostrar nada na tela: a Saga
chama o instalador, o app entra na conta sozinho, tira a antiga, se atualiza, aguenta uma versão com
defeito, abre com o Windows e sai do computador. Rode antes de cada versão. A Saga dele é de mentira: o
atualizador de verdade só foi conferido lendo o `latest.yml`.

`ferramentas/ensaiar-troca.mjs` roda a cada envio, no GitHub: sobe a Saga de verdade num contêiner, com
contas, mensagens, conversa e foto inventadas, e passa pela conferência, por um servidor quebrado, pela
troca, pela volta e pela troca outra vez, comparando o que cada pessoa vê. O banco de produção nunca
entrou em ensaio nenhum: quem o confere é o passo 3.
