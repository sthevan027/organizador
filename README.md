# Organizador

Limpeza profunda do Windows 10/11: o app **analisa** o computador, mostra o que está
parado ou ocupando espaço à toa e **só apaga o que você aprovar**.

> **Versão de teste (2.0.0-beta.1).** O instalador ainda não foi publicado.
> Ele sai como arquivo de teste do CI, e quem decide publicar é o dono do projeto.

## O que o app faz

- Analisa sem apagar nada: temporários do usuário, relatórios de erro do Windows,
  cache de navegadores (Chrome,
  Edge, Firefox), cache de ferramentas de desenvolvimento (npm, Yarn, pip, NuGet,
  Cargo), Lixeira, downloads antigos, restos de programas, pastas de compilação,
  arquivo de hibernação, temporários do Windows, componentes antigos do Windows e
  os maiores programas e pastas.
- Mostra cada item com tamanho, motivo e o que acontece se for limpo. Itens
  seguros vêm marcados; os que dependem de você **não vêm marcados**.
- Mostra uma prévia e pede confirmação antes de limpar.
- Guarda um histórico do que foi limpo e, se você ligar, avisa uma vez por semana
  quando houver bastante coisa para revisar.

## O que o app nunca faz

- **Nada sem confirmação.** Analisar só lê. Limpar só acontece depois da sua
  confirmação, e só nos itens que você marcou.
- **Nem tudo vai para a Lixeira, e a tela avisa antes de você confirmar.** Cada
  item mostra o destino (Lixeira ou apagado de vez), e a prévia soma os dois.
  - **Vão para a Lixeira (normalmente dá para desfazer):** só os **downloads antigos** e os
    **possíveis restos de programas**.
  - **São apagados de vez (sem volta):** arquivos temporários, relatórios de erro,
    cache do Chrome, Edge e Firefox, cache do npm, Yarn, pip, NuGet e Cargo, pastas
    de compilação, `node_modules` de projetos parados, a própria Lixeira esvaziada,
    a hibernação (o arquivo é apagado), temporários do Windows e componentes antigos
    do Windows. Os dois últimos usam a ferramenta do Windows ou a permissão de
    administrador.
  - Item grande demais para a Lixeira (mais de 90% da capacidade dela, ou capacidade
    que não deu para ler) **não é enviado**: o app o deixa onde está e avisa, em vez
    de deixar o Windows apagar de vez.
  - Se a Lixeira recusar um item, o app nunca o apaga de vez no lugar dela. Se mesmo
    assim o Windows apagar o item (ou parte dele) sem passar pela Lixeira, o
    resultado e o histórico avisam.
- **Não usa administrador no dia a dia.** O app roda como usuário comum. O
  administrador é pedido (com a janela de permissão do Windows) só em **3 itens**:
  temporários do Windows (`Windows\Temp`, só arquivos com mais de 7 dias),
  componentes antigos do Windows (`Dism /StartComponentCleanup`, sem `/ResetBase`,
  lento e sem volta) e hibernação (desliga e apaga o arquivo; dá para religar).
  Se você negar a permissão, o app segue funcionando e o restante não muda.
- **Não envia nenhum dado seu.** Só consulta o GitHub para saber se há versão nova.
  Não fica rodando em segundo plano. O aviso semanal é uma tarefa do Agendador do Windows que só **lê** o disco.
- Não segue atalhos de pasta (junction e link simbólico) para fora do que analisou.

## Instalar

1. Baixe o instalador `Organizador_<versão>_x64-setup.exe`.
2. Dê dois cliques. O Windows pede permissão de administrador: o app é instalado
   **para todos os usuários, em `C:\Program Files\Organizador`**. É nessa pasta que
   o ajudante com administrador (`organizador-ajudante.exe`) é aceito; fora dela, o
   app não pede administrador para nada.
3. O instalador não é assinado, então o Windows SmartScreen pode avisar
   "O Windows protegeu seu PC". Clique em "Mais informações" e depois em
   "Executar assim mesmo".

Instalação silenciosa (para quem administra): `Organizador_<versão>_x64-setup.exe /S`.

## Desinstalar

Configurações do Windows > Aplicativos > Aplicativos instalados > Organizador >
Desinstalar. Isso remove o programa, os atalhos, a entrada em "Aplicativos
instalados" e o **aviso semanal** (tarefa do Agendador e chaves do seu usuário).

O instalador só aceita pastas dentro de `Program Files`.

**O que fica:** o histórico de limpezas e a configuração do aviso, em
`%LOCALAPPDATA%\Organizador`, além dos dados do navegador embutido
(`%APPDATA%\com.sthevandev.organizador` e `%LOCALAPPDATA%\com.sthevandev.organizador`)
e uma chave de instalação do Windows. Para apagar tudo, marque a caixa de **apagar os dados do
aplicativo** no desinstalador (ou use `/S /DELETEAPPDATA` na linha de comando).

Os dados são apagados pelo próprio app, como usuário comum, na conta que está com a
área de trabalho aberta. **Sem área de trabalho aberta (por exemplo, numa instalação
remota como serviço), os dados ficam**; apague as três pastas acima à mão. Se o app não abrir ou passar do prazo, o desinstalador avisa. Se uma
delas for um atalho ou junção, ela e o destino ficam como estão. Se o app estiver
aberto, o desinstalador o fecha antes (na tela, pergunta antes de fechar).

**Reinstalar ou atualizar à mão desliga o aviso semanal.** Ao rodar o instalador de
novo e escolher "desinstalar antes de instalar" (a opção padrão), o Windows executa o
desinstalador sem avisar que é uma atualização, e ele remove o aviso. O app continua
instalado, mas o aviso fica desligado: **ligue de novo na tela "Aviso semanal" do app**.
Isso não acontece quando o instalador é chamado com `/UPDATE`.

Se o desinstalador for aberto por **outro** usuário administrador (você digita a
senha de outra conta na janela de permissão), o aviso é removido na conta que está
com a área de trabalho aberta. Se ele sobrar, só tenta abrir um programa que não
existe mais e é inofensivo: entre com o usuário original e rode
`schtasks /Delete /TN "Organizador - Aviso semanal" /F`. O melhor caminho é
**desligar o aviso no app antes de desinstalar**.

## Compilar

Veja [docs/desenvolvimento.md](docs/desenvolvimento.md) (como rodar, testar e gerar o
instalador). O contrato entre a tela e o motor está em [docs/contrato.md](docs/contrato.md).

## Limites conhecidos

- Só Windows 10/11 de 64 bits.
- Sem assinatura de código: o SmartScreen avisa na primeira vez.
- A limpeza de `Windows\Temp` pula pastas que outro programa mantém abertas e
  nomes de arquivo com texto inválido (ver os limites em [docs/contrato.md](docs/contrato.md)).
- O botão "Abrir/desinstalar" dos programas grandes ainda não está ligado.
- O aviso semanal é por usuário: cada conta do computador liga o seu.

## Licença

[LICENSE](LICENSE).
