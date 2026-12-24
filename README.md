<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/imagens/icone-escuro.svg">
  <img src="docs/imagens/icone-claro.svg" width="96" height="96" alt="Ícone do Varrebit: um disquete em pixels">
</picture>

# Varrebit

**Mostra o que está ocupando espaço à toa no Windows e só apaga o que você aprovar.**

<sub>Antes chamado Organizador.</sub>

[![CI do app](https://github.com/sthevan027/organizador/actions/workflows/app.yml/badge.svg?branch=main)](https://github.com/sthevan027/organizador/actions/workflows/app.yml)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/imagens/lista-escuro.png">
  <img src="docs/imagens/lista-claro.png" width="900" alt="Tela da lista do Varrebit: grupos Seguro, Você decide e Só para saber, com o tamanho de cada item e o botão Limpar selecionados">
</picture>

</div>

> [!IMPORTANT]
> **A versão 2.0 ainda não foi publicada.**
> A v1.0.0 em Releases é o app antigo, em Python, e não tem nada do que as imagens mostram.

## O que faz

- **Analisa sem apagar nada:** temporários, relatórios de erro, caches de navegadores
  e de ferramentas de programação, Lixeira, downloads antigos, restos de programas,
  pastas de compilação, hibernação, arquivos antigos do Windows e os maiores programas
  e pastas.
- **Explica cada item:** tamanho, motivo e o que acontece se for limpo.
- **Deixa a escolha com você:** o que é seguro vem marcado, o resto não.
- **Guarda um histórico** e, se você ligar, avisa uma vez por semana.

## Como funciona

As imagens usam dados de exemplo inventados.

### 1. Analisa

O app lê o disco e separa o que achou em três grupos.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/imagens/analisando-escuro.png">
  <img src="docs/imagens/analisando-claro.png" width="700" alt="Tela de análise em andamento, com o progresso e o que já foi encontrado">
</picture>

### 2. Você escolhe

Marque o que quiser. A conferência separa o que não tem volta do que vai para a Lixeira.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/imagens/confirmacao-escuro.png">
  <img src="docs/imagens/confirmacao-claro.png" width="700" alt="Tela Confira antes de apagar, com os itens sem volta e os que vão para a Lixeira">
</picture>

### 3. Confirma

Só depois do seu "sim" o app limpa. No fim ele mostra o que saiu e o que ficou.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/imagens/resultado-escuro.png">
  <img src="docs/imagens/resultado-claro.png" width="700" alt="Tela Limpeza concluída, com o espaço liberado e a lista do que foi apagado ou enviado para a Lixeira">
</picture>

## O que ele nunca faz

- **Nunca limpa sem confirmação.** Analisar só lê.
- **Nunca esconde o destino.** Só os downloads antigos e os possíveis restos de programas
  vão para a Lixeira. **Todo o resto é apagado de vez**, e a tela avisa antes.
- **Nunca usa administrador no dia a dia.** A permissão do Windows é pedida só em 3 itens:
  temporários do Windows, componentes antigos do Windows e hibernação.
- **Não envia nenhum dado seu.** Só consulta o GitHub para saber se há versão nova e
  baixa a atualização quando você clica. Não fica rodando em segundo plano.
- **Não segue atalhos de pasta** para fora do que analisou.

Detalhes em [Instalar, desinstalar e limites](docs/instalacao.md).

## Instalar

Quando o instalador for publicado: baixe o `Varrebit_<versão>_x64-setup.exe` **só pela
[página Releases deste repositório](https://github.com/sthevan027/organizador/releases)**. Antes de abrir, confira o
SHA-256 (a "impressão digital" do arquivo): no PowerShell, na pasta do download, rode
`Get-FileHash .\Varrebit_<versão>_x64-setup.exe` e compare o resultado com a linha desse
arquivo no `SHA256SUMS.txt`, que vem junto na mesma página. Se for diferente, não abra.

Ele pede administrador para instalar em `C:\Program Files\Varrebit`. O instalador é assinado
com um certificado próprio (`Sthevan.Dev`), não emitido por uma autoridade que o Windows já
conheça. Por isso o Windows ainda pode avisar "O Windows protegeu seu PC" ou mostrar
"Editor desconhecido": confira o SHA-256 antes, depois clique em "Mais informações" e
"Executar assim mesmo". Se o computador não tiver o WebView2 (componente da Microsoft que
mostra a tela do app), a primeira instalação precisa de internet; sem ela, o app não é
instalado. Para remover, use "Aplicativos instalados" nas Configurações.

Antes de instalar ou remover, leia o [guia completo](docs/instalacao.md): o que fica no
computador, o aviso semanal e os limites conhecidos. Só Windows 10/11 de 64 bits.

## Tecnologias

<p>
  <img src="docs/imagens/tecnologias/tauri.svg" width="20" height="20" alt=""> Tauri 2 &nbsp;&nbsp;
  <img src="docs/imagens/tecnologias/rust.svg" width="20" height="20" alt=""> Rust 1.100 &nbsp;&nbsp;
  <img src="docs/imagens/tecnologias/react.svg" width="20" height="20" alt=""> React 19 &nbsp;&nbsp;
  <img src="docs/imagens/tecnologias/typescript.svg" width="20" height="20" alt=""> TypeScript 6 &nbsp;&nbsp;
  <img src="docs/imagens/tecnologias/vite.svg" width="20" height="20" alt=""> Vite 8 &nbsp;&nbsp;
  <img src="docs/imagens/tecnologias/vitest.svg" width="20" height="20" alt=""> Vitest 5 &nbsp;&nbsp;
  <img src="docs/imagens/tecnologias/bun.svg" width="20" height="20" alt=""> Bun 1.4
</p>

<sub>[Origem e licença dos ícones](docs/imagens/tecnologias/LICENCAS.md)</sub>

## Estrutura do projeto

| Pasta ou arquivo | O que tem |
| --- | --- |
| `src/` | Tela em React e TypeScript, com os testes |
| `src/telas/` | Uma tela por arquivo |
| `src-tauri/src/analise/` | Motor que analisa e limpa, em Rust |
| `src-tauri/src/ajudante/` | Parte que roda com administrador |
| `src-tauri/src/aviso/` | Aviso semanal |
| `src-tauri/windows/` | Passos extras do instalador |
| `contrato/` | Exemplos das mensagens entre a tela e o motor |
| `docs/` | Documentação e imagens |
| `scripts/` | Teste do instalador no CI |

## Rodar e testar

Precisa de Windows, [Rust](https://rustup.rs) e [Bun](https://bun.sh).

```sh
bun install
bun run tauri dev
bun run test
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

Mais em [desenvolvimento](docs/desenvolvimento.md) e no
[contrato entre tela e motor](docs/contrato.md).

## Licença

[MIT](LICENSE).
