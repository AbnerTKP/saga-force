# SAGA FORCE

O app novo da Saga, em Rust, sem navegador dentro. Ele vai substituir a Saga (Legacy) num dia só,
com as contas e as mensagens levadas junto. Até lá, a Saga continua como está, no repositório dela.

Hoje isto é um esqueleto: a janela abre, e ainda não há call. O plano está no `CLAUDE.md`.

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
cargo run --features foto -- --foto fotos/janela.png
```

A primeira compilação passa por quase 300 pacotes no Windows. Num computador com pouca memória livre,
`cargo run -j 1` compila um por vez.

## Pastas

```
crates/nucleo/  o que não precisa de tela, som nem rede: regra e tema, com os testes
crates/app/     a janela (GPUI)
```
