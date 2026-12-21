# Desenvolvimento

Pré-requisitos: Windows 10/11, [Rust](https://rustup.rs) (a versão fica em
`rust-toolchain.toml`), [Bun](https://bun.sh) e o WebView2 (já vem no Windows 11).

```sh
bun install                              # dependências da tela
bun run tauri dev                        # abre o app em modo desenvolvimento
bun run test                             # testes da tela (vitest)
bunx tsc --noEmit                        # checagem de tipos
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
python -m pytest                         # testes do código Python antigo
```

A pasta `src-tauri/target` fica grande (vários GB). Apague com
`cargo clean --manifest-path src-tauri/Cargo.toml` quando não precisar.

O contrato entre tela e motor está em [`contrato.md`](contrato.md).

## Motor de análise (só leitura)

O motor fica em `src-tauri/src/analise/`. Ele só lê o disco: não cria, não muda
e não apaga nada nas pastas analisadas. Locais vêm de uma lista fixa; atalhos de
pasta (junction e link simbólico) não são seguidos.

- **Raiz de teste.** Os testes rodam o motor numa pasta temporária no lugar do
  disco real. Esse caminho só existe com a feature `raiz-de-teste`
  (`--raiz-de-teste <pasta>` ou a variável `ORGANIZADOR_RAIZ_DE_TESTE`); sem a
  pasta, o programa aborta. O build final não tem a feature: ele recusa o
  argumento e ignora a variável, e esses textos não existem no binário. O CI
  confere isso (passo "E24").
- **Rodar a análise sem abrir o app.** `cargo run --manifest-path src-tauri/Cargo.toml --release --example analisar`
  imprime só códigos de item, tempos e contagens (nunca nomes ou caminhos).
- **Testes com a feature:**
  `cargo test --manifest-path src-tauri/Cargo.toml --locked --features raiz-de-teste`.
  Alguns testes usam `mklink /J`, `icacls` e `git`; se o ambiente não permitir
  (por exemplo, link simbólico sem privilégio), o teste avisa e é pulado.
