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

**Nome antigo.** O app se chamava Organizador. A versão 2.0 nunca foi publicada com esse nome, então
nada é migrado: quem tiver um instalador de teste do Organizador remove o programa antes. Os dois
usam pastas, tarefa e chaves diferentes.

O instalador é por máquina (`installMode: perMachine`): vai para `C:\Program Files\Varrebit`,
onde o app aceita o ajudante com administrador. O ajudante entra como "sidecar" (`externalBin`)
e é instalado ao lado do app como `varrebit-ajudante.exe` (sem o sufixo do alvo).
O ajudante só entra num arquivo de configuração à parte (`src-tauri/tauri.instalador.conf.json`),
para `cargo test` e `tauri dev` não precisarem dele.

```sh
cargo build --manifest-path src-tauri/Cargo.toml --release --bin varrebit-ajudante
mkdir -p src-tauri/binaries
cp src-tauri/target/release/varrebit-ajudante.exe src-tauri/binaries/varrebit-ajudante-x86_64-pc-windows-msvc.exe
bun run tauri build --config src-tauri/tauri.instalador.conf.json --bundles nsis
```

O instalador sai em `src-tauri/target/release/bundle/nsis/`. **Não instale nem desinstale no
seu computador para testar**: o teste de instalar e desinstalar roda só no CI (job `instalador`
de `.github/workflows/app.yml`, com `scripts/testar-instalador.ps1`, que se recusa a rodar fora
do GitHub Actions). O CI também guarda o instalador como artefato (`varrebit-instalador-teste`);
nada é publicado.

Os casos do app instalado ficam em `.github/workflows/instalador-casos.yml`. À mão, rodam todos.
Num PR para a `main` que mexe no que entra no instalador (Rust, tela, ícones, contrato,
dependências e configuração do build), nos scripts de teste ou nos workflows, rodam só
`juncoes`, `atualizacao` e `admin-apagando`; `comum-outro-admin` segue manual. Essa verificação não é obrigatória
(pulada pelo filtro, ficaria pendente e travaria o merge): **"pulado" não é prova** de que
os casos passam.

Ganchos em `src-tauri/windows/hooks.nsh`:

- instalar: só aceita pasta dentro de Program Files (vale também para `/D=`);
- antes de apagar os arquivos: fecha o app (macro `CheckIfAppIsRunning` do Tauri) e roda
  `varrebit.exe --remover-aviso` como usuário comum (tira a tarefa de aviso daquela conta,
  "Varrebit - Aviso semanal <SID>", e as duas chaves do usuário). Como garantia, o gancho também
  apaga a tarefa e as chaves da conta que está desinstalando. Rodando como SYSTEM (ferramenta de
  gestão, sem área de trabalho), saem as tarefas de aviso de todas as contas, mas as duas chaves
  em `HKCU` de cada pessoa e o `aviso.json` ficam. Sem ser SYSTEM, as tarefas de outras contas
  ficam no Agendador (apontam para um programa que já não existe e não fazem nada);
- com "apagar dados do aplicativo" marcado: a mesma chamada leva `--apagar-dados`
  (`src/apagar_dados.rs`: `%LOCALAPPDATA%\Varrebit` só com os arquivos que o app cria, e as duas
  pastas `com.sthevandev.varrebit`; pasta que é atalho ou junção fica como está). O gancho zera
  `$DeleteAppDataCheckboxState`, para o modelo do Tauri não apagar nada nas pastas do usuário, e
  repete depois só a limpeza das chaves do instalador. Sem área de trabalho aberta, os dados ficam.
  Ao atualizar a versão do `tauri-cli`, confira se o `installer.nsi` ainda lê essa variável só
  depois do gancho.

A pasta `src-tauri/target` fica grande (vários GB). Apague com
`cargo clean --manifest-path src-tauri/Cargo.toml` quando não precisar.

O contrato entre tela e motor está em [`contrato.md`](contrato.md).

## Atualização do app

O app procura `latest.json` na última versão publicada no GitHub, só aceita versão final e maior,
com assinatura que leve a mesma versão, e confere de novo o arquivo gravado antes de executar.
A compilação não assina nada (`createUpdaterArtifacts` fica desligado): a assinatura do
`setup.exe` é um passo separado da publicação, com
`tauri signer sign --app-version <versão> <setup.exe>`.

A chave pública em `src-tauri/tauri.conf.json` ainda é a de teste. Antes de publicar, este
comando tem que passar (hoje ele falha de propósito):

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --test publicacao -- --ignored
```

O ensaio de ponta a ponta (versão instalada recebe a seguinte, e o que não confere é recusado)
roda só no CI: job `atualizacao`, com `scripts/ensaio-atualizacao.ps1`. A feature
`ensaio-atualizacao` existe só para ele e não entra no app publicado.

## Motor de análise (só leitura)

O motor fica em `src-tauri/src/analise/`. Ele só lê o disco: não cria, não muda
e não apaga nada nas pastas analisadas. Locais vêm de uma lista fixa; atalhos de
pasta (junction e link simbólico) não são seguidos.

- **Raiz de teste.** Os testes rodam o motor numa pasta temporária no lugar do
  disco real. Esse caminho só existe com a feature `raiz-de-teste`
  (`--raiz-de-teste <pasta>` ou a variável `VARREBIT_RAIZ_DE_TESTE`); sem a
  pasta, o programa aborta. O build final não tem a feature: ele recusa o
  argumento e ignora a variável, e esses textos não existem no binário. O CI
  confere isso (passo "E24").
- **Rodar a análise sem abrir o app.** `cargo run --manifest-path src-tauri/Cargo.toml --release --example analisar`
  imprime só códigos de item, tempos e contagens (nunca nomes ou caminhos).
- **Testes com a feature:**
  `cargo test --manifest-path src-tauri/Cargo.toml --locked --features raiz-de-teste`.
  Alguns testes usam `mklink /J`, `icacls` e `git`; se o ambiente não permitir
  (por exemplo, link simbólico sem privilégio), o teste avisa e é pulado.
