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
