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
```

## Instalador (NSIS)

O instalador é por máquina (`installMode: perMachine`): vai para `C:\Program Files\Organizador`,
onde o app aceita o ajudante com administrador. O ajudante entra como "sidecar" (`externalBin`)
e é instalado ao lado do app como `organizador-ajudante.exe` (sem o sufixo do alvo).
O ajudante só entra num arquivo de configuração à parte (`src-tauri/tauri.instalador.conf.json`),
para `cargo test` e `tauri dev` não precisarem dele.

```sh
cargo build --manifest-path src-tauri/Cargo.toml --release --bin organizador-ajudante
mkdir -p src-tauri/binaries
cp src-tauri/target/release/organizador-ajudante.exe src-tauri/binaries/organizador-ajudante-x86_64-pc-windows-msvc.exe
bun run tauri build --config src-tauri/tauri.instalador.conf.json --bundles nsis
```

O instalador sai em `src-tauri/target/release/bundle/nsis/`. **Não instale nem desinstale no
seu computador para testar**: o teste de instalar e desinstalar roda só no CI (job `instalador`
de `.github/workflows/app.yml`, com `scripts/testar-instalador.ps1`, que se recusa a rodar fora
do GitHub Actions). O CI também guarda o instalador como artefato (`organizador-instalador-teste`);
nada é publicado.

Ganchos em `src-tauri/windows/hooks.nsh`:

- instalar: só aceita pasta dentro de Program Files (vale também para `/D=`);
- antes de apagar os arquivos: fecha o app (macro `CheckIfAppIsRunning` do Tauri) e roda
  `organizador.exe --remover-aviso` como usuário comum (tira a tarefa "Organizador - Aviso semanal"
  e as chaves do usuário). Se não houver área de trabalho aberta, a tarefa e as chaves saem pelas
  ferramentas do Windows e o `aviso.json` fica como estava;
- com "apagar dados do aplicativo" marcado: a mesma chamada leva `--apagar-dados`
  (`src/apagar_dados.rs`: `%LOCALAPPDATA%\Organizador` só com os arquivos que o app cria, e as duas
  pastas `com.sthevandev.organizador`; pasta que é atalho ou junção fica como está). O gancho zera
  `$DeleteAppDataCheckboxState`, para o modelo do Tauri não apagar nada nas pastas do usuário, e
  repete depois só a limpeza das chaves do instalador. Sem área de trabalho aberta, os dados ficam.
  Ao atualizar a versão do `tauri-cli`, confira se o `installer.nsi` ainda lê essa variável só
  depois do gancho.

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
