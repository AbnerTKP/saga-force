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

A confirmar com o dono: que ninguém digite a senha de novo na troca. Está pronto assim, com o FORCE
lendo o login e os ajustes `cantinho.*` que a Saga guardou naquele computador.

## As fases

O esqueleto, a primeira call, o dia a dia, a live inteira, o servidor em Rust e o ensaio da troca estão
escritos (18 e 19/12/2026). Falta o que só acontece fora daqui:

- **A call de verdade, com gente dos dois lados, começou em 19/12/2026**, com o FORCE instalado no computador
  do dono e os amigos na Saga. A voz vai e volta; um amigo ainda a ouviu um pouco abafada, e falta ele dizer se
  os consertos de `eco.rs` e dos 80 kb/s resolveram. A regra do dono continua valendo: se a voz não for e voltar
  sem eco e a live não aparecer em 1080p, o caminho muda antes da troca. O que não
  depende de ouvido foi provado em 19/12/2026 com duas contas e um LiveKit neste PC (`call_inteira.rs`): o
  mudo do moderador, o aviso de quem é movido, a própria live, e o servidor de voz caindo e voltando no meio
  de uma live, que volta sozinha em uns 4,5 s.
- **O Mac com alguém na frente.** No GitHub, o `.dmg` abre, desenha, a janela anda pela faixa, e a live leva
  a tela a 57 quadros e o som sem o nosso. Lá não há câmera, e nenhuma pessoa o abriu ainda.
- **O Linux está parado a pedido do dono** (19/12/2026). O AppImage abre e desenha num Fedora, no X11 e no
  Wayland, e captura a 1080p com 60 quadros. Ficar ausente sozinho foi escrito, e o teste dele
  falha no GitHub, no X11: é por onde recomeçar.
- **O dia da troca**, que tem roteiro em `docs/dia-da-troca.md` e só começa com o sim do dono.

## Como a call está montada

- `crates/call` tem um **ator só** (`ator.rs`), numa thread com o runtime do tokio. Os comandos da
  janela e os eventos do LiveKit passam pela mesma fila, e depois de cada um o estado inteiro é lido
  da sala de novo. A janela lê um `watch` e nunca espera pela rede.
- **O que os apps trocam na call é protocolo da Saga** (`nucleo/src/protocolo.rs`): os atributos
  `assistindo`, `surdo` e `tocaMusica`, e o soundboard e a música com fonte `Unknown`. Renomear faz a
  marca sumir para quem está na Saga.
- **A live dos outros só é pedida ao servidor quando se escolhe assistir**, imagem e som
  (`nucleo/src/audivel.rs`). `auto_subscribe` fica desligado por isso.
- **O eco da live tem duas defesas diferentes.** No microfone, é o cancelamento do WebRTC, a quem
  contamos tudo o que sai no alto-falante (`microfone.rs`). No som do computador, é a captura por processo
  do Windows deixando de fora a nossa árvore, e no Mac o próprio sistema (`som_do_pc.rs`).
- **No Windows, o microfone é pedido cru** (`crates/som/src/aparelhos/windows.rs`). Sem pedir, o som já
  chega passado pelo redutor de ruído e pelo cancelamento de eco do fabricante, e com os nossos por cima a
  voz sai abafada: foi o que um amigo ouviu em 19/12/2026, na primeira call de verdade, com a Saga limpa
  no mesmo microfone. O Chromium pede cru, e o cpal não sabe pedir, então quem abre somos nós. O
  registro diz se abriu com ou sem os filtros. Não se diz ao Windows que é uma conversa: pela
  documentação, ele baixaria o volume do jogo.
- **De fone, o cancelamento de eco sai do caminho** (`eco.rs`). Com duas pessoas falando juntas, ele tomava a
  voz de uma pelo eco da outra: nos primeiros dez segundos sumia 48% da fala, e aos cinquenta, 7%. Sem ele,
  0,3%. É fone quando algo toca e o microfone continua quieto; volta a ser caixa de som quando o volume do
  microfone sobe e desce junto com o que toca. Na dúvida, o cancelamento fica, e com ele ligado as vozes
  juntas continuam se engolindo. Medido em 19/12/2026 com fala sintética; a Saga não se conseguiu medir nisso.
- **A voz vai a 80 kb/s, e não aos 48 de sempre do SDK e da Saga.** A 48 ou 64, a compressão tirava de 2 a
  3 dB entre 4 e 8 kHz, que é onde a fala fica clara; a 80 chega igual. No resto do caminho (ganho, ruído, RNNoise),
  os dois apps deram o mesmo espectro, com a mesma fala.
- **Pelo IPv6, a VPS fica a 132 ms; pelo IPv4, a 8.** O LiveKit oferece os dois, e no meio de uma call o WebRTC
  pode trocar de um para o outro: em 19/12/2026 o dono ficou onze minutos com 118 ms e voltou sozinho. O
  conserto é no `livekit.yaml` da VPS (`rtc: ips: excludes: ["::/0"]`), provado aqui na mesma versão 1.9.12,
  e só entra com o sim do dono, porque pede reiniciar o LiveKit. O SDK não deixa escolher pelo app.
- **Escolhido, um microfone ou uma saída de som vale de novo assim que reconecta.** Enquanto está fora, vale
  o do sistema. No microfone é o Windows que avisa (`aparelhos/windows.rs`); na saída, pergunta-se a cada
  segundo, e só enquanto se toca na de reserva (`saida.rs`). Sem isso, um fone que piscava deixava a pessoa
  no microfone do notebook até sair da call. O que está ligado e não abre (preso por outro programa) também
  cede o lugar ao do sistema, na terceira tentativa. Nunca exercido desligando um aparelho de verdade.
- **O mudo do moderador vale até a própria pessoa abrir o microfone.** A faixa fica muda sem ninguém daqui
  ter pedido, e é assim que se percebe. Antes, acertar a sala a reabria em meio segundo, e "Mutar para
  todos" não fazia nada com quem está no FORCE.
- **Guarde a faixa, nunca o número dela (`sid`).** Depois de uma queda inteira o SDK põe as mesmas faixas no
  ar com outro número. Parar a live com o número velho não parava nada, e os outros continuavam vendo. Na
  volta, o que se contava aos outros (a quem assisto, sem fone) também precisa ser contado de novo.
- **Quem está falando se mede aqui** (`call/src/fala.rs`), do som que passa pela mesa. O aviso do servidor
  chega uns 130 ms depois, medido na Saga. Ele só vale para quem está sem fone, quando não há som a medir.
- **A live escolhida vale mais um minuto depois de sair do ar** (`call/src/assistindo.rs`): quem transmite
  troca de janela ou cai e volta, e ninguém clica em "Assistir" de novo. A própria live se vê direto da
  captura, sem dar a volta pela internet.
- **Quem é movido vai na hora**: o servidor da Saga manda um aviso pela call, e ele só faz o app perguntar
  já. O aviso não é a ordem, porque qualquer um da call pode forjar um igual.
- **O som que sai é de uma mesa nossa** (`crates/som/src/mesa.rs`), porque o SDK só sabe calar uma faixa:
  sem ela não haveria volume por pessoa.
- **Quem cai volta sozinho, sem limite de tentativas** (`chamada.rs`): a cada 3 s no começo, a cada 30 s
  depois. Só um "não pode" do servidor, ou a pessoa desligar, encerra.
- **A live por cima do jogo é só do Windows**, como na Saga. No Mac e no Wayland um app comum não pode
  ficar sempre na frente e deixar o clique passar.
- **A miniatura de cada janela só falta no Wayland**: lá, começar a capturar abre a pergunta do sistema,
  e quem escolhe a janela é ela.
- **No Mac a tela é gravada por nós** (`call/src/mac.rs`), e não pelo WebRTC: ele abre o seletor do macOS
  por cima do nosso, e até alguém escolher nele a live fica preta.
- **No Windows também** (`call/src/tela/windows.rs`). O WebRTC espera a placa de vídeo devolver cada
  quadro antes de olhar o seguinte: com um jogo aberto são uns 30 ms, e a live pedida a 60 ficava entre
  34 e 45 quadros. A nossa deixa vários a caminho e entrega todos os que o Windows dá (50 a 57, com o
  mesmo jogo). Medido em 19/12/2026, alternando as duas. A do WebRTC ficou de reserva, e o diário diz
  quando ela entra. Três armadilhas, cada uma com o seu teste:
  - A `GraphicsCapture.dll` sai da memória com uma thread dela ainda rodando quando a janela gravada
    fecha, e o programa inteiro cai. Por isso ela é carregada de propósito e nunca solta.
  - A janela que muda de tamanho e fica quieta não manda outro quadro: a captura recomeça.
  - O aviso de que a janela fechou só chega a thread com fila de mensagens: pergunta-se se ela existe.
- **Quadro que chega não prova captura.** Enquanto nada é capturado, o LiveKit manda um quadro preto a cada
  100 ms, do tamanho pedido. O teste da tela aceitou isso no Mac: "1080p a 10,0 quadros", sem tela
  nenhuma. Hoje ele pede a espera num tamanho impossível, e ela não se confunde com o que é de verdade.
- **No Windows o GPUI não tem superfície de vídeo.** Cada quadro da live vira uma imagem nova, e a
  anterior precisa ser solta com `drop_image`, ou a memória da placa de vídeo cresce sem parar.
  Mesmo solta, a placa demora a devolvê-la: com quadros de 1080p o programa oscilou entre 330 e
  960 MB. Por isso o quadro chega do tamanho em que aparece (`Vitrine::cabe_em`): no palco de 792
  pontos, ficou em 252 MB, contra 106 MB com a imagem parada. Medido em 18/12/2026 com a janela
  escondida; em tela cheia volta a ser 1080p.
- **A call tem um diário** (`call/src/diario.rs`), que vai para o registro de erros com a marca `[call]`:
  quem entrou e caiu e por quê, o microfone e a saída que não abrem, e como vai cada faixa (tamanho,
  quadros, banda, perda, se havia som). Até 19/12/2026 não ficava nada, e uma call de teste que desse
  errado não contaria por quê. Ele nunca leva nome, título de janela nem crachá; identidades, sim (`u5`).
- **O GPUI guarda para sempre toda imagem que abre, e um GIF inteiro, com todos os quadros.** Por isso as
  imagens passam por `imagens.rs`, que solta a que saiu da tela, e os GIFs por `filmes.rs`, que os abre
  quadro a quadro. O dono viu o FORCE gastar mais memória que a Saga: num passeio por quatro perfis e uma
  sala de fotos, ia de 59 a 696 MB e não voltava. Hoje para em 99. Imagem nova usa `Pedido::fonte`, e
  nunca `img(url)` direto.
- **Medir memória com a janela escondida exige uma `foto` de vez em quando.** O DirectX só devolve a
  textura solta quando um quadro é apresentado; sem isso a bancada mostra um vazamento que não existe.
- **O endereço da produção é um IP com certificado próprio, e isso pede duas coisas na call.** As
  autoridades vão dentro do programa (`rustls-tls-webpki-roots`), porque o Windows só baixa uma raiz
  quando precisa dela. E a biblioteca de criptografia é escolhida em `Call::nova`: as dependências
  trazem duas, e sem a escolha entrar em qualquer call segura quebra. O teste
  `o_certificado_da_producao_e_aceito` cobre as duas sem entrar em nada.
- **O quadro da live fica fora do fluxo** (`absolute`). Dentro dele, a proporção da imagem empurra a
  coluna e os botões para fora da janela.

## Como o app conversa com o servidor

- **O chat pergunta a partir da última mensagem que uma pergunta trouxe, e não da última da tela**
  (`trazida`, em `chat.rs`). A minha aparece na hora, com o número dela: se um amigo escreveu um instante
  antes, o número dele é menor, e a dele nunca chegaria. A Saga teve o mesmo defeito (23/09/2026).
- **Trocar de servidor não espera o `/eu`.** As salas pedem por si e insistem quando a rede falha. Antes, uma
  falha nessa hora deixava o app vazio até alguém o reabrir.
- **O menu de um servidor só abre depois que ele chega.** O que se pode fazer lá é o cargo de lá que diz, e
  aberto na hora ele mostrava as permissões do servidor de antes.

## O bot de música

- **O `yt-dlp` vem antes da primeira música, e não na hora dela** (`deixar_pronto`, cinco segundos depois de
  entrar numa call em que a pessoa pode tocar). Em 20/12/2026, minutos depois da troca, o bot "dava mensagem mas
  nada ocorria": era a primeira música de cada computador, que esperava 24 MB calada em "Procurando…", e a
  faixa desistia em 30 s. Agora a mensagem diz quanto falta, a faixa espera a busca acabar, e versão nova do
  programa vem por trás (antes, a música a esperava). **A causa no computador do amigo não foi vista**: o
  registro dele (`[música]`) é que diz. O `tar` do Windows também não abre caminho com letra fora da tabela do
  sistema, e por isso roda dentro da pasta, só com o nome da versão.
- **O que já se descartou dessa falha, medido em 20/12/2026 no Windows do dono:** falta de motor de JavaScript
  (36 de 36 músicas que o grupo já tinha pedido foram achadas sem ele), o arquivo não virar som (webm e m4a, do
  começo e do meio: `toda_musica_baixada_vira_som`), a permissão do cargo e a escolha do anfitrião. A versão 1.0.0
  não anotava por que a busca falhou; da 1.0.1 em diante o registro diz. A versão do `yt-dlp` se pergunta por dois
  caminhos, como na Saga: a página do GitHub e, se ela falhar, a API.
- **O download recusado é refeito na hora, até três vezes, em vez de a música ser pulada** (`insistir`, em
  `musica/src/lib.rs`). O YouTube acha a música e recusa o arquivo ao acaso (HTTP 403). Medido em
  19/12/2026, com 80 músicas: 18 recusadas na primeira, 13 delas vieram na segunda e as outras 5 na
  terceira. Cada tentativa leva uns 4 s.
- **Não há motor de JavaScript, e a Saga tem um** (o Electron dela). O `yt-dlp` avisa que um dia o YouTube vai
  exigir. Foi medido embutir um QuickJS no próprio app (`--js-runtimes quickjs:<programa>`, que só é chamado
  com `--help` e `--script <arquivo>`, e precisa de um `structuredClone`): a resposta é a mesma do Node, mas em
  30 s contra 4, com um jogo aberto. Nesse dia, é isso ou baixar o Deno como se baixa o `yt-dlp`.
- **Quando o YouTube mudar**, o teste `o_youtube_de_verdade` diz o que quebrou. Ele não faz som nem abre janela.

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
- **Nunca se compila na VPS.** O `Dockerfile` só embala um binário de Linux já pronto, feito no GitHub.
- **O servidor novo mora em outra pasta da VPS (`/root/saga-force`) e usa os dados da Saga onde eles
  estão.** O LiveKit e o Caddy continuam no compose dela: é por isso que a troca não derruba call.

## Como o app se instala e se atualiza

- **O instalador é nosso** (`crates/instalador`), com o app comprimido dentro. Vale para a primeira vez,
  para cada versão e para quem vem da Saga, que o chama como chamava o dela (`/S --force-run --updated`).
  Instala só para a conta de quem usa, e por isso nunca pede senha de administrador.
- **A telinha de "Atualizando…" é do instalador** (`tela.rs`), porque é ele que está vivo enquanto o app
  troca. Vindo da Saga ela não aparece: a Saga já mostra a dela, que o instalador fecha no fim.
- **Um programa aberto não se apaga, mas muda de nome.** É assim que a versão nova entra com o app ainda
  na tela, e o velho sai na próxima.
- **Quem entrega as versões é o servidor** (`/atualizacao`), e não o GitHub: nasceu assim com este repositório
  privado, e ficou porque o app já fala com ele. O app confere tamanho e soma. Não há assinatura além disso e do HTTPS, como na Saga.
- **Uma versão que não pega é tentada uma vez só.** O número dela fica escrito antes de chamar o
  instalador; se o app voltar o mesmo, ele entra e só avisa. Sem isso, um instalador com defeito abriria e
  fecharia o app de todo mundo para sempre.
- **A Saga antiga sai do computador quando o FORCE já entrou na conta e o servidor responde
  `/atualizacao`**, que só o novo conhece. Antes disso ela é a garantia de alguém conseguir conversar.
- **A abertura em chamas passa toda vez** (`estreia.rs`), a pedido do dono em 19/12/2026 ("toda vez que alguém
  abrir, até eu pedir pra parar"). A primeira versão, um círculo vermelho crescendo sobre o azul, ele achou
  ruim: queria "algo que remetesse a uma chama mesmo, tipo queimando a logo antiga e aparecendo a nova".
- **O fogo é uma simulação feita no processador**, porque o GPUI não deixa escrever programas para a
  placa de vídeo. Custa de 4 a 9 ms por quadro, e só enquanto passa. O `recursos/nome.png` é o "SAGA FORCE" em
  Figtree ExtraBold, porque a letra precisa ser um desenho para pegar fogo. `--tela estreia-1700 --foto` mostra
  qualquer instante dela.
- **Na primeira vez nada se pula**, a pedido do dono em 20/12/2026: nem a abertura, nem as telas. O clique que
  apressa a abertura só vale depois (`apresentado`, nos ajustes), e o "Continuar" do gráfico espera ele queimar.
- **A introdução (`introducao.rs`) aparece uma vez por computador**, e só onde a Saga já esteve: quem nunca a
  teve não precisa saber que ela mudou. O dono pediu "uns modais com gráficos mostrando a % do consumo e dizendo
  que é em rust agora", e entre três desenhos escolheu a barra que queima (`barras.rs`). Só os botões a fecham.
- **O X não fecha, esconde** (`bandeja.rs`), a pedido do dono em 20/12/2026: "quero só que ele se esconda igual o
  discord e fique la no canto". O app fica no ícone ao lado do relógio, com a call e tudo; sai-se dele pelo botão
  direito, em Sair. Na primeira vez o Windows conta isso num aviso. **Sem o ícone no lugar, o X fecha de verdade**:
  esconder seria sumir com o app. O ícone tem a própria linha de execução, porque o menu aberto para quem o abriu.
  No Mac o X esconde o app, que fica no Dock; no Linux, fecha. `ferramentas/ensaiar-bandeja.py` prova tudo isso
  sem mostrar nada na tela de ninguém.
- **Com o app sempre aberto, é ao ligar o computador que a versão nova entra.** Desligando, o instalador não é
  chamado: o Windows o mataria no meio, e a versão contaria como já tentada.
- **O fogo é um só** (`fogo.rs`), para a abertura e para as barras. Ao mexer nele, compare a abertura com a de
  antes: o mesmo instante dá sempre o mesmo desenho.
- **A abertura fica por cima de tudo** (`deferred` com a prioridade mais alta, em `janela.rs`). Sem isso, o cartão
  do Pix e os recados apareciam com a logo ainda queimando. Camada nova usa prioridade menor que a dela.
- **O login herdado vale só enquanto não existe `ajustes.json`.** Quem sai da conta no FORCE não volta a
  entrar pela sessão que a Saga deixou.
- **`Lugar::de_ensaio` põe tudo numa pasta e num canto do registro que o Windows não olha.** Teste de
  instalação usa isso, e nunca as pastas do dono.

## Como trabalhamos

- Commits em Conventional Commits, em pt-BR, pequenos. Sem rodapé de atribuição.
- **O repositório é público desde 21/12/2026** (quem abriu foi o dono): com ele privado, o GitHub parou de compilar
  quando a cota do mês acabou, e Mac, Linux e servidor só se fazem lá. Nada de `.env`, chave, relato ou dado de
  gente de verdade, nem em teste, nem no registro que o CI deixa nos ramos `ci/*`.
- **Sem Mac livre, o GitHub cancela o trabalho em quinze minutos, sem rodar nada**, e o registro em `ci/mac`
  continua o da vez anterior. Confira a data dele, e peça de novo com `gh run rerun <n> --failed`.
- Tela nova começa pelo desenho, com opções para o dono escolher, antes do código.
- **Não abrir janela no computador do dono.** A foto escondida (ver o `README.md`) mostra a tela.
- Teste usa `Aparelhos::DeMentira`: nem microfone nem alto-falante do dono entram em teste. E teste
  novo não abre porta para a rede, porque o firewall do Windows pergunta na tela. O `call_inteira.rs`
  abre, e não há como evitar: o WebRTC não usa 127.0.0.1. Só rode com o sim do dono.
- O que só foi verificado no papel se diz. Som, câmera, Mac e Linux dependem do dono.
- O código do Zed que fala com o LiveKit é GPL: serve para aprender, não para copiar. O GPUI e o
  SDK do LiveKit são Apache 2.0.
- O `nucleo` não depende de tela, som nem rede. Regra nova mora lá, com teste.
