# Instalar, desinstalar e limites

Vale da versão 2.0 em diante. A v1.0.0 em Releases
é o app antigo, em Python, e não segue este guia.

## Instalar

**Tinha um instalador de teste com o nome antigo, Organizador?** Desinstale antes.
Nada é migrado: os dados antigos ficam para trás.

1. Baixe o instalador `Varrebit_<versão>_x64-setup.exe` **só pela
   [página Releases deste repositório](https://github.com/sthevan027/organizador/releases)**.
2. Antes de abrir, confira o SHA-256 (a "impressão digital" do arquivo). No PowerShell,
   na pasta do download:

   ```powershell
   Get-FileHash .\Varrebit_<versão>_x64-setup.exe
   ```

   O código em `Hash` tem que ser igual ao da linha desse arquivo no `SHA256SUMS.txt`,
   que vem junto na mesma página (maiúsculas e minúsculas não importam). Se for
   diferente, apague o arquivo e não abra.
3. Dê dois cliques. O Windows pede permissão de administrador: o app é instalado
   **para todos os usuários, em `C:\Program Files\Varrebit`**. É nessa pasta que
   o ajudante com administrador (`varrebit-ajudante.exe`) é aceito; fora dela, o
   app não pede administrador para nada.
4. O instalador é assinado com um certificado próprio (`Sthevan.Dev`), não emitido
   por uma autoridade que o Windows já conheça. Por isso o Windows SmartScreen ainda
   pode avisar "O Windows protegeu seu PC", e o pedido de administrador pode mostrar
   "Editor desconhecido". Depois de conferir o SHA-256, clique em "Mais informações"
   e em "Executar assim mesmo".

Se o computador não tiver o WebView2 (componente da Microsoft que mostra a tela do
app), o instalador o baixa: a primeira instalação precisa de internet. Sem internet
nesse caso, o app não é instalado.

O instalador só aceita pastas dentro de `Program Files`. Fora dela, ele não instala
nada e sai com o código 2; com `/S`, sem nenhuma mensagem na tela. A pasta de destino
é removida se ficar vazia. Limites: uma pasta vazia que já existia também pode sumir,
e as pastas-mãe criadas pelo `/D=` ficam. Pasta com arquivos, junção e o destino dela
ficam como estão. Se alguma pasta do caminho for um atalho ou junção, ou não der para
conferir, nada é removido, mesmo que a pasta de destino esteja vazia.

Instalação silenciosa (para quem administra): `Varrebit_<versão>_x64-setup.exe /S`.

## Atualizar

O app consulta o GitHub para saber se há versão nova: ao abrir (no máximo uma vez por
dia) ou quando você pede. Ele não envia nenhum dado seu. A atualização só é baixada e
instalada quando você clica; o Windows pede permissão de administrador, o app fecha e
abre de novo. O aviso semanal, o histórico e as configurações continuam como estavam.

## Desinstalar

Configurações do Windows > Aplicativos > Aplicativos instalados > Varrebit >
Desinstalar. Isso remove o programa, os atalhos, a entrada em "Aplicativos
instalados" e o **aviso semanal** (tarefa do Agendador e chaves do seu usuário).

**O que fica:** o histórico de limpezas e a configuração do aviso, em
`%LOCALAPPDATA%\Varrebit`, além dos dados do navegador embutido
(`%APPDATA%\com.sthevandev.varrebit` e `%LOCALAPPDATA%\com.sthevandev.varrebit`)
e uma chave de instalação do Windows. Para apagar esses dados, marque a caixa de **apagar os dados do
aplicativo** no desinstalador (ou use `/S /DELETEAPPDATA` na linha de comando).

Os dados são apagados pelo próprio app, como usuário comum, na conta que está com a
área de trabalho aberta. **Sem área de trabalho aberta (por exemplo, numa instalação
remota como serviço), os dados ficam**; apague as três pastas acima à mão. Se o app
não abrir ou passar do prazo, o desinstalador avisa. Se uma delas for um atalho ou
junção, ela e o destino ficam como estão. Se o app estiver aberto, o desinstalador o
fecha antes (na tela, pergunta antes de fechar).

**Reinstalar ou atualizar à mão desliga o aviso semanal.** Ao rodar o instalador de
novo e escolher "desinstalar antes de instalar" (a opção padrão), o Windows executa o
desinstalador sem avisar que é uma atualização, e ele remove o aviso. O app continua
instalado, mas o aviso fica desligado: **ligue de novo na tela "Aviso semanal" do app**.
Isso não acontece na atualização feita pelo próprio app, nem quando o instalador é
chamado com `/UPDATE`.

**O aviso semanal é por conta.** Desinstalar tira o aviso de quem desinstalou (e o da
conta que está com a área de trabalho aberta, se for outra, por exemplo quando você
digita a senha de outro administrador na janela de permissão). O de outras contas do
computador pode sobrar: só tenta abrir um programa que não existe mais e é inofensivo.
Para tirar, entre na conta que ligou o aviso e rode no PowerShell:

```powershell
Get-ScheduledTask -TaskName "Varrebit - Aviso semanal*" | Unregister-ScheduledTask
```

O caminho mais simples continua sendo **cada conta desligar o aviso no app antes de
desinstalar**. Se a desinstalação rodar como SYSTEM (ferramenta de gestão, sem área de
trabalho), saem as tarefas de aviso de todas as contas, mas ficam as chaves de cada
pessoa e o `aviso.json`.

## O que vai para a Lixeira e o que é apagado de vez

Cada item mostra o destino, e a prévia soma os dois antes de você confirmar.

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

## Administrador

O app roda como usuário comum. O administrador é pedido (com a janela de permissão
do Windows) só em **3 itens**:

- temporários do Windows (`Windows\Temp`, só arquivos com mais de 7 dias);
- componentes antigos do Windows (`Dism /StartComponentCleanup`, sem `/ResetBase`,
  lento e sem volta);
- hibernação (desliga e apaga o arquivo; dá para religar).

Se você negar a permissão, o app segue funcionando e o restante não muda.

## Limites conhecidos

- Só Windows 10/11 de 64 bits.
- Assinatura com certificado próprio: o Windows ainda pode avisar na primeira vez.
- A limpeza de `Windows\Temp` pula pastas que outro programa mantém abertas e
  nomes de arquivo com texto inválido (ver os limites em [contrato.md](contrato.md)).
- O botão "Abrir/desinstalar" dos programas grandes ainda não está ligado.
- O aviso semanal é por usuário: cada conta do computador liga o seu.
