# SAGA FORCE

O app novo em Rust que vai substituir a Saga (Legacy). É masculino: "o SAGA FORCE". A Saga mora
em outro repositório (`AbnerTKP/saga`), e **nada do FORCE entra lá**: nem código, nem desenho, nem
documento. O contrário vale para ler: a Saga é a referência de como cada coisa se comporta, e os
`docs/decisoes/` dela guardam o que já foi tentado e deu errado.

## O que o dono decidiu

Em 14/12/2026 e 18/12/2026. O quadro completo, com as opções recusadas, está no canvas
https://claude.ai/artifact/ETCrw9MG74F7rB3fobrcZQ.

- **Tudo em Rust, nativo**: GPUI na tela e o SDK Rust do LiveKit na call. Sem webview.
- **Sem jogos.** Xadrez, Dama, Catan e Garagem não vêm, e acabam para todos no dia da troca.
- **Uma troca só, quando estiver pronto.** Não há período com dois servidores. Contas e mensagens
  são levadas, e a Saga, ao abrir, se atualiza como sempre, só que instalando o FORCE.
- **O app primeiro**, falando a língua do servidor Node de hoje. O servidor em Rust vem depois e
  fica pronto antes da troca.
- **O tema é o Brasa** (`crates/nucleo/src/tema.rs`), com a logo vermelha e a caixa de novidades.

A confirmar com o dono: que ninguém digite a senha de novo na troca. O FORCE leria o login e os
ajustes `cantinho.*` que a Saga guardou naquele computador.

## As fases

0. Esqueleto: a janela abrindo e os testes rodando. Feito em 18/12/2026.
1. **Está aqui.** A primeira call: uma janela no Windows, com alguém na Saga do outro lado. Passa se a voz vai e
   volta sem eco, a live da Saga aparece em 1080p, a tela sai com som sem devolver a voz dos outros,
   e o tamanho, a memória e o processador ficam medidos ao lado da Saga. **Se não passar, o caminho
   muda para o Tauri antes de qualquer tela refeita.**
2. O dia a dia: salas, chat, anexos, conversas privadas, perfis, cargos, avisos.
3. A live inteira: câmera, palco, overlay, soundboard, bot de música, "Jogando…".
4. O servidor em Rust, lendo o mesmo banco.
5. Ensaio da troca, com uma cópia do banco, no Windows, no Mac e no Linux.
6. O dia da troca.

## Como a call está montada

- `crates/call` tem um **ator só** (`ator.rs`), numa thread com o runtime do tokio. Os comandos da
  janela e os eventos do LiveKit passam pela mesma fila, e depois de cada um o estado inteiro é lido
  da sala de novo. A janela lê um `watch` e nunca espera pela rede.
- **O que os apps trocam na call é protocolo da Saga** (`nucleo/src/protocolo.rs`): os atributos
  `assistindo`, `surdo` e `tocaMusica`, e o soundboard e a música com fonte `Unknown`. Renomear faz a
  marca sumir para quem está na Saga.
- **A live dos outros só é pedida ao servidor quando se escolhe assistir**, imagem e som
  (`nucleo/src/audivel.rs`). `auto_subscribe` fica desligado por isso.
- **O eco da live tem duas defesas diferentes.** No microfone, é o cancelamento do WebRTC, que
  conhece o que sai no alto-falante porque o `PlatformAudio` cuida dos dois. No som do computador, é a
  captura por processo do Windows deixando de fora a nossa árvore (`som_do_pc.rs`).
- **O SDK não tem volume por pessoa.** Dá para calar uma faixa, e só. O volume de cada um, na fase
  do dia a dia, pede uma mesa de som nossa no lugar da saída do `PlatformAudio`.
- **No Windows o GPUI não tem superfície de vídeo.** Cada quadro da live vira uma imagem nova, e a
  anterior precisa ser solta com `drop_image`, ou a memória da placa de vídeo cresce sem parar.
  Mesmo solta, a placa demora a devolvê-la: com quadros de 1080p o programa oscilou entre 330 e
  960 MB. Por isso o quadro chega do tamanho em que aparece (`Vitrine::cabe_em`): no palco de 792
  pontos, ficou em 252 MB, contra 106 MB com a imagem parada. Medido em 18/12/2026 com a janela
  escondida; em tela cheia volta a ser 1080p, e isso se resolve na fase da live inteira.
- **O endereço da produção é um IP com certificado próprio, e isso pede duas coisas na call.** As
  autoridades vão dentro do programa (`rustls-tls-webpki-roots`), porque o Windows só baixa uma raiz
  quando precisa dela. E a biblioteca de criptografia é escolhida em `Call::nova`: as dependências
  trazem duas, e sem a escolha entrar em qualquer call segura quebra. O teste
  `o_certificado_da_producao_e_aceito` cobre as duas sem entrar em nada.
- **O quadro da live fica fora do fluxo** (`absolute`). Dentro dele, a proporção da imagem empurra a
  coluna e os botões para fora da janela.

## Como o servidor está montado

`crates/central` é o porte do servidor Node da Saga, sem os jogos: o mesmo banco e a mesma API. O app
de hoje fala com ele sem saber da troca.

- **Três camadas, conferidas por `tests/arquitetura.rs`:** `rotas/` sabe HTTP e não sabe SQL; a regra
  (os módulos da raiz) não sabe de nenhum dos dois; o SQL mora em `repositorios/`, um arquivo por
  tabela, e no `banco.rs`.
- **Uma linha de execução e uma conexão com o banco**, porque a VPS tem um núcleo e o SQLite responde
  em microssegundos. O que bloqueia (senha, disco, rede) vai para fora, e a senha vai uma de cada vez:
  em paralelo, dezenas de palpites de um código seriam conferidos antes de o primeiro erro contar.
- **A migração é reconhecida pela posição em `migracoes.rs`.** A lista é a da Saga inteira, com as dos
  jogos. Migração nova só no fim, e enquanto a Saga existir ela nasce lá primeiro.
- **As rotas dos jogos não existem (404), mas os campos deles no `/rooms` continuam, vazios:** o app
  de hoje quebraria sem eles.
- **Onde o Node respondia 500 por tropeçar no tipo de um campo, aqui é 400 com motivo.** Fora isso,
  diferença entre os dois é defeito daqui. Quem acha é `compat/`: os testes HTTP da Saga contra este
  binário, e o `lado-a-lado.test.mjs`, que passa o mesmo roteiro nos dois e compara cada resposta.
- **Nunca se compila na VPS.** O `Dockerfile` só embala um binário de Linux já pronto.

## Como trabalhamos

- Commits em Conventional Commits, em pt-BR, pequenos. Sem rodapé de atribuição.
- O repositório é privado. Nada de `.env`, chave ou dado de gente de verdade.
- Tela nova começa pelo desenho, com opções para o dono escolher, antes do código.
- **Não abrir janela no computador do dono.** A foto escondida (ver o `README.md`) mostra a tela.
- Teste usa `Aparelhos::DeMentira`: nem microfone nem alto-falante do dono entram em teste. E teste
  novo não abre porta para a rede, porque o firewall do Windows pergunta na tela.
- O que só foi verificado no papel se diz. Som, câmera, Mac e Linux dependem do dono.
- O código do Zed que fala com o LiveKit é GPL: serve para aprender, não para copiar. O GPUI e o
  SDK do LiveKit são Apache 2.0.
- O `nucleo` não depende de tela, som nem rede. Regra nova mora lá, com teste.
