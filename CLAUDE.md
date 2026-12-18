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

0. Esqueleto: a janela abrindo e os testes rodando. **Está aqui.**
1. A primeira call: uma janela no Windows, com alguém na Saga do outro lado. Passa se a voz vai e
   volta sem eco, a live da Saga aparece em 1080p, a tela sai com som sem devolver a voz dos outros,
   e o tamanho, a memória e o processador ficam medidos ao lado da Saga. **Se não passar, o caminho
   muda para o Tauri antes de qualquer tela refeita.**
2. O dia a dia: salas, chat, anexos, conversas privadas, perfis, cargos, avisos.
3. A live inteira: câmera, palco, overlay, soundboard, bot de música, "Jogando…".
4. O servidor em Rust, lendo o mesmo banco.
5. Ensaio da troca, com uma cópia do banco, no Windows, no Mac e no Linux.
6. O dia da troca.

## Como trabalhamos

- Commits em Conventional Commits, em pt-BR, pequenos. Sem rodapé de atribuição.
- O repositório é privado. Nada de `.env`, chave ou dado de gente de verdade.
- Tela nova começa pelo desenho, com opções para o dono escolher, antes do código.
- **Não abrir janela no computador do dono.** A foto escondida (ver o `README.md`) mostra a tela.
- O que só foi verificado no papel se diz. Som, câmera, Mac e Linux dependem do dono.
- O código do Zed que fala com o LiveKit é GPL: serve para aprender, não para copiar. O GPUI e o
  SDK do LiveKit são Apache 2.0.
- O `nucleo` não depende de tela, som nem rede. Regra nova mora lá, com teste.
