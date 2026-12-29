# Contrato entre a tela e o motor

Fonte em código: `src-tauri/src/contrato.rs` (Rust) e `src/contrato.ts` (TypeScript). Os dois são checados contra os mesmos exemplos em `contrato/exemplos/*.json`. Se este texto e o código divergirem, o código com os testes vale.

## Regras gerais

1. **A tela manda só códigos, nunca caminhos.** O único campo com caminho é `sub_itens[].caminho_exibicao`, que vai do motor para a tela só para exibição. Nenhum pedido da tela tem campo de caminho.
2. **O motor manda códigos, a tela traduz.** Erros, bloqueios, motivos de listagem e motivos de pulo são códigos em `snake_case`. Não há `mensagem` em nenhum tipo.
3. **Datas** em RFC 3339 UTC. **Tamanhos** em bytes inteiros.
4. **Uma operação por vez** (análise ou limpeza). Outra tentativa dá `ja_existe_operacao_em_andamento`.
5. **A análise vale 30 minutos** (`valida_ate`) e serve para uma limpeza só.
6. **Nada é apagado nesta etapa.** Os comandos de análise (`iniciar_analise`, `resultado_analise`, `verificar_item`, `operacao_atual`, `cancelar` da análise) só leem. Os de limpeza e histórico respondem `nao_implementado`, com validação onde há validador. O aviso semanal (`aviso_semanal`, `ler_aviso_semanal`, `aberto_pelo_aviso`) está implementado (tarefa 7). Item sem nada a limpar (0 bytes) não é listado. Item que precisa de administrador aparece como `precisa_admin`, com tamanho estimado, sem pedir permissão.
7. Repositório público: exemplos sem caminho pessoal (`C:\Exemplo\...` apenas).

## Unidade de limpeza e sub-itens

`limpar` e `previa_limpeza` recebem **unidades**:

- um item **sem** sub-itens (`temporarios_usuario`), ou
- um **sub-item** (`downloads_antigos_01`).

Se o motor não conseguir ler o PATH do Windows, ou não puder montar por inteiro a lista de programas instalados (lista do Windows ou pasta de programas recusada ou ilegível), `restos_programas` vem como aviso, com o mesmo texto nos dois casos: `so_para_saber`, tamanho e quantidade 0, sem `sub_itens`, `destino` nem `acao`. A tela mostra só o nome e a `explicacao`, sem tamanho, fora das somas e contagens; uma análise só com ele conta como sem nada para limpar.

Itens com `sub_itens` (downloads, possíveis restos de programas, pastas de compilação, `node_modules`) nunca vêm marcados e o código do item **não vale** (`item_tem_sub_itens`). `tamanho_bytes` e `quantidade_arquivos` do item são a soma dos sub-itens. Códigos são únicos na análise inteira.

## Itens

| Campo | Notas |
|---|---|
| `grupo` | `seguro`, `voce_decide`, `so_para_saber` |
| `estado` | `disponivel`, `bloqueado`, `precisa_admin`. Coerente com `bloqueio` e `precisa_admin` |
| `bloqueio` | `{ codigo }`: `navegador_aberto`, `programa_em_uso`, `sem_permissao`, `admin_negado` |
| `motivo_listagem` | `mais_de_7_dias`, `mais_de_30_dias`, `sem_uso_ha_90_dias`, `projeto_parado_ha_60_dias`, `programa_nao_encontrado`, `pasta_de_compilacao`, `cache_refeito_sozinho`, `maior_programa_instalado`, `pasta_grande` |
| `destino` | `lixeira` ou `definitivo`. `null` só em `so_para_saber` |
| `acao` | `abrir_desinstalar`. Só em `so_para_saber` |
| `ultimo_uso`, `ultimo_uso_confiavel` | data pode faltar; sem data, `ultimo_uso_confiavel` é `false` |
| `vem_marcado` | só `seguro`, sem bloqueio e sem sub-itens |
| `explicacao` | texto curto fixo do item (por que ele existe e o que acontece se for limpo) |
| `tamanho_estimado` | `true` quando o tamanho é estimativa (ex.: o que exige admin para medir) e não soma exata. Existe no item e no sub-item |
| `sub_itens` | itens do tipo pasta/programa. `so_para_saber` **não tem sub-itens** |

**Item bloqueado não pode ser marcado.** A tela desativa a caixa e mostra o botão "verificar de novo" (`verificar_item`). O motor também confere de novo na hora de apagar.

## Comandos

| Comando | Entrada | Saída | Efeito |
|---|---|---|---|
| `iniciar_analise` | , | `{ analise_id }` | só lê |
| `resultado_analise` | `analise_id` | `Analise` | só lê |
| `verificar_item` | `analise_id`, `codigo` | `Item` atualizado | só lê; confere o bloqueio de novo. Se `codigo` é de um sub-item, devolve o **item pai** atualizado (com todos os sub-itens) |
| `previa_limpeza` | `{ analise_id, codigos }` | `PreviaLimpeza` | só calcula; totais vêm do motor |
| `limpar` | `{ analise_id, previa_id, codigos, confirmacao }` | `{ limpeza_id }` | apaga (etapa 5) |
| `resultado_limpeza` | `limpeza_id` | `ResultadoLimpeza` | só lê; também detalha o histórico |
| `cancelar` | `operacao_id` | `{ operacao_id, estado }` | |
| `operacao_atual` | , | `OperacaoAtual` ou `null` | retomar depois de recarregar. Traz `analise_id` (na análise é igual a `operacao_id`; na limpeza é a análise usada) para a tela recuperar os nomes dos itens |
| `historico` | `{ pagina, por_pagina }` | `PaginaHistorico` | só lê |
| `aviso_semanal` | `ConfigAvisoSemanal` | `EstadoAvisoSemanal` | agenda |
| `ler_aviso_semanal` | , | `EstadoAvisoSemanal` | só lê |
| `aberto_pelo_aviso` | , | `boolean` | `true` uma única vez: o app foi aberto ao clicar no aviso; a tela vai direto para a análise |

Evento `aberto_pelo_aviso` (sem payload): o app **já estava aberto** e a pessoa clicou no aviso. O app tem instância única; a segunda abertura repassa os argumentos à primeira (sem criar outro motor), que traz a janela para frente e emite o evento. A tela só vai para a análise (nunca para a confirmação, nada pré-marcado); se houver limpeza em andamento, não a interrompe e fica na tela atual. Só o argumento exato `--abrir-analise` conta; qualquer outro valor é ignorado. Os arquivos `aviso.json` e `historico.json` são gravados de forma atômica (arquivo temporário único por processo + renomear), então o modo `--aviso-semanal` pode rodar com a janela aberta. **Limite conhecido:** `aviso.json` é lido, alterado e gravado de volta. Se o modo `--aviso-semanal` e a janela salvarem no mesmo instante, um dos campos (a configuração ou o último resultado) pode ser sobrescrito pelo outro. O arquivo nunca fica corrompido e o próximo salvamento corrige. Aceito como limite.

Ao ligar o aviso, o app registra primeiro as chaves do usuário e depois cria a tarefa. Se algo falhar, nada fica pela metade: sem tarefa antes, as chaves novas são desfeitas; com tarefa antes, ela continua como estava. A resposta é `agendamento_falhou` e a configuração salva não muda.
| `executar_acao_item` | `{ analise_id, codigo, acao }` | , | só `abrir_desinstalar`, lista fixa |
| `religar_hibernacao` | , | , | liga a hibernação de novo, pelo ajudante com administrador (tarefa 8). Lento: espera a permissão do Windows. Erros: `admin_negado` (permissão negada ou ajudante não instalado: nada mudou), `resultado_incerto` (começou e falhou ou demorou demais: não dá para confirmar), `ja_existe_operacao_em_andamento` |

### `limpar`: o que é recusado, em ordem

`nenhum_item_selecionado`, `confirmacao_ausente`, `analise_nao_encontrada`, `analise_expirada`, depois por código: `item_desconhecido`, `item_nao_limpavel` (grupo `so_para_saber`), `item_tem_sub_itens`, `item_bloqueado`; depois `confirmacao_divergente` se `bytes_exibidos` não for a soma das unidades (cada código conta uma vez). Essa parte é validação pura (`validar_pedido_limpeza`).

Por fim vêm as conferências de estado do motor: `analise_ja_usada`, `previa_invalida` e, por último, `ja_existe_operacao_em_andamento`.

`previa_invalida`: o `previa_id` faltou, não existe, já foi usado, é de outra análise, ou `codigos`/`bytes_exibidos` não são os daquela prévia. `codigos` tem de ser exatamente o da prévia sem `sera_pulado`, em qualquer ordem. Uma prévia nova invalida a anterior, e o código vence junto com a análise. Pedido recusado não gasta a análise nem a prévia.

**Quando a análise passa a contar como usada:** no instante em que `limpar` é **aceito** e devolve um `limpeza_id`. Pedido recusado, em qualquer ponto da lista acima, **não gasta** a análise: a pessoa corrige e manda de novo com a mesma análise, enquanto valer. Limpeza que falha ou é cancelada depois de aceita **já gastou** a análise; é preciso analisar de novo.

### Ordem da Lixeira em `limpar`

O item "Lixeira" (esvaziar a Lixeira, sem volta) pode vir junto com itens de destino `lixeira` (downloads, possíveis restos de programas), que têm volta. Para não perder de vez o que a tela prometeu que dá para recuperar:

1. **A Lixeira é sempre esvaziada antes de qualquer item ser enviado para ela**, seja qual for a ordem dos `codigos` no pedido. O motor ordena; a tela não precisa cuidar disso.
2. **Conferência logo antes de esvaziar:** se a Lixeira mudou depois da análise (entrou algo que a pessoa não viu), o motor **não a esvazia**. Pula o item "Lixeira" com o motivo `mudou_desde_analise` (o mesmo código já usado nos outros itens; não há código novo) e a tela pede para analisar de novo. O esvaziamento, quando acontece, continua vindo antes de qualquer envio para a Lixeira na mesma limpeza.
3. Se esvaziar falhar ou for cancelado, o motor **não tenta de novo** no fim da mesma limpeza. O item "Lixeira" vai para `erros` (ou `pulados` com `cancelado`) e os itens de destino `lixeira` seguem normalmente.
4. Vale também com a Lixeira só no pedido ou sem ela: sem o item "Lixeira", nada é esvaziado.

### O que a tela manda em `limpar` e o que é "pulado"

A prévia (`previa_limpeza`) já confere de novo e marca em `sera_pulado` os itens que o motor sabe que vai pular. Para que um item mostrado como "será pulado" **nunca** seja apagado se o bloqueio sumir no meio do caminho:

1. A tela manda em `limpar` **só os códigos sem `sera_pulado`**, com `bytes_exibidos = bytes_total` da prévia.
2. `bytes_total`, `bytes_para_lixeira` e `bytes_definitivos` contam **só o que não será pulado**. `bytes_pulados` é a soma dos itens com `sera_pulado` e fica **fora** de `bytes_total`. A regra `bytes_total = bytes_para_lixeira + bytes_definitivos` continua.
3. A validação do motor não muda: `bytes_exibidos` tem de ser a soma das unidades enviadas.
4. Se **todos** forem pulados, não há o que limpar: `bytes_total` é 0 e a tela não deixa confirmar.

### Regra do instantâneo

`limpar` apaga **somente o que foi mostrado e confirmado**: o que estava no instantâneo da análise. Arquivo novo que apareceu depois fica de fora. Se um item mudou desde a análise, é pulado com `mudou_desde_analise`. Uma pasta só é removida se ficar vazia. O mesmo vale dentro de cada pasta: arquivo que surgiu depois da análise **não é apagado e não entra na soma** do resultado; o item fica com `mudou_desde_analise` quando a diferença impede de apagar só o que foi mostrado. Na hora de apagar o motor confere de novo (bloqueio, uso, atalhos) e pula com um `MotivoPulo`.

### `executar_acao_item`

Lista fixa: hoje só `abrir_desinstalar` (abre a tela de desinstalar programas do Windows), e só em itens que a trazem em `acao`. Fora disso: `acao_nao_permitida`. Itens `so_para_saber` são recusados em `limpar`.

## Campos de data e contagem

| Onde | Campo | Notas |
|---|---|---|
| `Analise` | `criada_em` | quando a análise terminou; `valida_ate` = `criada_em` + 30 min |
| `ResultadoLimpeza` e `ResumoLimpeza` | `iniciada_em`, `terminada_em` | RFC 3339 UTC |
| `PreviaLimpeza` | `previa_id` | texto aleatório, novo a cada chamada; vai no `PedidoLimpeza` |
| `PreviaLimpeza` | `com_admin` | lista de códigos dos itens que o ajudante com administrador vai tentar |
| `ItemApagado` | `arquivos_apagados` | quantidade de arquivos que saíram; `bytes_liberados` é a soma do tamanho do que foi apagado |
| `ItemApagado` | `sem_lixeira` | `true` só quando o plano era a Lixeira e o item sumiu sem chegar lá (a Lixeira recusou ou não confirmou, mas o Windows apagou o item). Exige `destino` `definitivo`; os bytes entram em `bytes_liberados` (o espaço foi mesmo liberado) e nunca em `bytes_enviados_lixeira`. Não é motivo de pulo nem erro: o item não ficou. |
| `ResumoLimpeza` | `itens_sem_lixeira` | quantos `ItemApagado` têm `sem_lixeira`; guardado no histórico para o aviso não sumir |
| `ItemPulado` | `arquivos_pulados` | quantidade de arquivos que ficaram |
| `UltimoAviso` | `executado_em` | quando o aviso rodou pela última vez |
| `ConfigAvisoSemanal` | `dia`, `hora`, `minuto` | `dia`: `segunda`, `terca`, `quarta`, `quinta`, `sexta`, `sabado`, `domingo`; `hora` 0 a 23; `minuto` 0 a 59, horário local |

### Motivos de pulo (`MotivoPulo`)

`em_uso`, `recente`, `atalho_para_fora`, `mudou_desde_analise`, `sem_permissao`, `admin_negado`, `resultado_incerto`, `navegador_aberto`, `cancelado`, `nao_eh_de_projeto`, `ja_nao_existe`, `lixeira_recusou`, `nao_cabe_na_lixeira`. Os que só existem em código: `recente` (arquivo mexido há pouco), `atalho_para_fora` (atalho/junção que aponta para fora da pasta analisada) e `nao_eh_de_projeto` (`target` ou `node_modules` sem arquivo de projeto ao lado; ou pasta de projeto, incluindo `bin` e `obj`, não ignorada pelo Git, com arquivo versionado, com o Git sem resposta, com `.git` dentro ou que não pôde ser lida inteira, tudo isso barrado já na análise e conferido de novo na limpeza; `bin` e `obj` sem projeto ao lado não contam como pasta de compilação, e a análise não registra motivo para elas), `ja_nao_existe` (o item sumiu entre a análise e a limpeza; não é erro e não soma bytes) e `lixeira_recusou` (o Windows não aceitou mandar para a Lixeira, ex.: caminho com mais de 259 caracteres; o item fica onde estava e nunca é apagado de vez no lugar) e `nao_cabe_na_lixeira` (o item, medido inteiro sem seguir atalhos, passa de 90% da capacidade da Lixeira do volume, ou a capacidade não pôde ser lida: o motor não envia, para o Windows não apagar de vez; o item fica onde estava).

Para pasta de compilação e `node_modules`, o motor considera os arquivos `.gitignore`, as regras globais do Git e o índice do repositório. Regra só em `.git/info/exclude` não conta, e worktree, submódulo ou repositório ainda sem índice não são oferecidos.

## Lixeira e espaço liberado

Cada item tem `destino`. A Lixeira não libera espaço até ser esvaziada, por isso resultado e histórico separam:

- `bytes_liberados`: espaço liberado de verdade (destino `definitivo`);
- `bytes_enviados_lixeira`: movido para a Lixeira (destino `lixeira`).

Em cada `ItemApagado`, `lixeira` implica `bytes_liberados == 0` e `definitivo` implica `bytes_enviados_lixeira == 0`. Os totais do resultado são a soma da lista. A prévia traz `bytes_total = bytes_para_lixeira + bytes_definitivos` (sem o que será pulado), e `bytes_total` é o `bytes_exibidos` do pedido.

`bytes_liberados` é a **soma do tamanho do que foi apagado**, não a diferença medida no disco antes e depois (outros programas mexem no disco ao mesmo tempo).

### O que ficou: `apagados`, `pulados` e `erros`

- O **mesmo `codigo`** pode estar em `apagados` e em `pulados` (item limpo em parte, por exemplo um arquivo em uso no meio de uma pasta). `apagados` conta o que saiu; `pulados` conta o que ficou, com o motivo.
- `ItemPulado` e `ErroItem` trazem `bytes_nao_apagados` (em item limpo em parte, só a parte que ficou). `ResultadoLimpeza.bytes_nao_apagados` é a soma das duas listas.
- Arquivo que **já não existia** na hora de apagar não é erro e não entra em nenhuma soma (nem bytes, nem arquivos).
- No exemplo (`resultado_limpeza.json`): `temporarios_usuario` tem 4180 arquivos em `apagados` e 20 em `pulados` (`em_uso`), 4200 no total da análise. O anunciado fecha: `bytes_anunciados = bytes_liberados + bytes_enviados_lixeira + bytes_nao_apagados`. O código não impõe essa igualdade (arquivos que sumiram sozinhos a quebram).
- **Contagens do histórico:** `itens_apagados`, `itens_pulados` e `itens_com_erro` contam **entradas de cada lista**. Um item limpo em parte conta em duas. Ninguém soma esses três números.

### Nomes no histórico

`nome` em `ItemApagado`, `ItemPulado` e `ErroItem` é o nome real do arquivo ou da pasta **só** na resposta de uma limpeza recém-terminada, em memória. O arquivo do histórico guarda apenas `codigo` e `item_pai`, nunca o nome de um arquivo real. Ao ler de volta (`resultado_limpeza` ou `historico`), `nome` traz o nome do **item pai** (ex.: "Downloads antigos"); em item sem `item_pai`, é o nome fixo do item. Log e histórico não têm nome real de arquivo (caso E18 do plano de testes).

## Eventos

Um canal por tipo de operação, sempre com `operacao_id` (o `analise_id` ou o `limpeza_id`). No máximo 10 por segundo; o último tem estado final.

| Evento | Payload |
|---|---|
| `analise:progresso` | `operacao_id`, `estado`, `item_atual`, `itens_concluidos`, `itens_total` (pode ser `null`), `bytes_encontrados`, `erro` |
| `limpeza:progresso` | igual, com `bytes_liberados` e `bytes_enviados_lixeira` no lugar de `bytes_encontrados` |

`itens_total` nulo: barra indeterminada. O percentual é calculado pela tela. Estados: `em_andamento`, `cancelando`, `concluida`, `cancelada`, `falhou`.

## Histórico e aviso semanal

- `PaginaHistorico`: `pagina`, `por_pagina`, `total`, `total_paginas`, `limpezas`. O histórico fica sempre em `%LOCALAPPDATA%\Varrebit`, um por conta. Cada resumo traz `bytes_liberados`, `bytes_enviados_lixeira`, `itens_apagados`, `itens_pulados`, `itens_com_erro`. Detalhes: `resultado_limpeza(limpeza_id)`.
- `EstadoAvisoSemanal`: `config`, `agendamento_ativo` (falso com `ligado` verdadeiro = agendamento falhou), `proxima_execucao`, `ultimo_resultado`.

## Códigos de erro e nomes usados na tela

| Código | Nome em `organizador-telas.md` |
|---|---|
| `analise_expirada` | ANALISE_EXPIRADA |
| `ja_existe_operacao_em_andamento` | LIMPEZA_EM_ANDAMENTO |
| `limpeza_em_andamento` | LIMPEZA_EM_ANDAMENTO (ao pedir `resultado_limpeza` de uma limpeza que ainda não terminou) |
| `item_desconhecido` | ITEM_FORA_DA_LISTA |
| `admin_negado` | ADMIN_NEGADO |
| `resultado_incerto` | RESULTADO_INCERTO |
| `sem_permissao` | SEM_PERMISSAO |
| `disco_ausente` | DISCO_AUSENTE |
| `operacao_cancelada` e estado `cancelada` | CANCELADO |

`NAVEGADOR_ABERTO` e `EM_USO` não são erros de comando: são códigos de bloqueio e de pulo. Também existem: `analise_nao_encontrada`, `analise_em_andamento`, `analise_ja_usada`, `operacao_nao_encontrada`, `nenhum_item_selecionado`, `confirmacao_ausente`, `confirmacao_divergente`, `previa_invalida`, `item_nao_limpavel`, `item_tem_sub_itens`, `item_bloqueado`, `acao_nao_permitida`, `historico_indisponivel`, `pagina_invalida`, `configuracao_invalida`, `agendamento_falhou`, `nao_implementado`, `interno`.

## Campos pedidos pela tela

Cobertos: todos os P1 e os P2 da seção 6 de `organizador-telas.md`, com `valida_ate` no papel de `expira_em`. **Fora desta etapa (P3):** versão do contrato e do motor, contagem de arquivos anulável.

## Notas de desenho para as próximas etapas

- **Aviso semanal:** fica só no Agendador de Tarefas do Windows, criado pelo app quando a pessoa liga o aviso e removido quando desliga. O app **não** usa a chave `Run` do Registro nem pasta Inicializar (o Defender trata isso como persistência). `agendamento_ativo` e o erro `agendamento_falhou` refletem esse agendamento.
- **Aviso semanal (tarefa 7):** tarefa `Varrebit - Aviso semanal <SID da conta>` (uma por conta do computador) no Agendador do usuário atual, sem administrador (`LeastPrivilege`), semanal, chamando o app com `--aviso-semanal`. Esse modo só analisa (nunca chama limpeza, Lixeira ou administrador; há teste que prova isso), grava o resultado em `aviso.json` e mostra uma notificação com o total (itens seguros e "você decide" sem administrador). Abaixo de 100 MiB, ou sem nada a limpar, **não há notificação**, mas o resultado fica salvo em `ultimo_resultado`. Clicar abre o app (`--abrir-analise`) e `aberto_pelo_aviso` devolve `true` uma vez. Desligar remove a tarefa e as chaves do usuário (`varrebit-aviso`, AppUserModelId). **Desinstalador (tarefa 9):** chamar `varrebit.exe --remover-aviso`; remove a tarefa, desliga o aviso e não cria nada. O teste real do Agendador roda só na CI (`GITHUB_ACTIONS`) e remove a tarefa no fim.
- **Testes da Etapa 3:** o motor, no build de teste, exige uma raiz de teste e aborta se ela faltar. Esse desvio existe só no build de teste (`cfg(test)` ou recurso de teste) e nunca no app final. Não faz parte do contrato com a tela.
- **Ajudante com administrador (tarefa 8):** programa separado (`varrebit-ajudante.exe`), instalado em Program Files ao lado do app, aberto só quando preciso, pelo pedido de permissão do Windows (UAC), e fechado ao terminar. Nunca fica em segundo plano. Lista fixa por código: `temporarios_windows` (só `Windows\Temp`, arquivos com mais de 7 dias, sem seguir atalho), `componentes_windows` (só `Dism /Online /Cleanup-Image /StartComponentCleanup`, **sem** `/ResetBase`; lento e **sem volta**), `hibernacao` (desliga; apaga o arquivo de hibernação) e `religar_hibernacao` (comando `religar_hibernacao`). O app manda só o código, nunca caminho; o ajudante recusa qualquer outro pedido (código de saída 2), recusa se não estiver com administrador e confere tudo de novo do lado dele. A resposta volta no código de saída do processo, sem canal aberto. Permissão negada vira `admin_negado` (nada mudou); falha ou prazo estourado depois de começar vira `resultado_incerto`, tanto no pulo do item quanto no comando, e os bytes não contam como liberados; o app segue e os itens sem administrador não mudam. Fora de Program Files (ex.: build de desenvolvimento) o ajudante conta como indisponível: itens `precisa_admin` seguem recusados com `nao_implementado`. **O instalador (NSIS, por máquina, em Program Files, com o ajudante ao lado do app) é a tarefa 9; ver `docs/desenvolvimento.md`.** Tela: o botão "Religar hibernação" é com a haynna; só faz sentido depois de `hibernacao` concluída e deve avisar que pede permissão.
- **Prazo e cancelamento no passo com administrador:** (1) Se o DISM passar do prazo (2 h), o ajudante **não o mata**: matar o `Dism.exe` no meio do `StartComponentCleanup` pode deixar o serviço de componentes pela metade. Ele só para de esperar e devolve falha (o app mostra `resultado_incerto` no item); o DISM termina sozinho. O `powercfg` (instantâneo, prazo de 60 s) é encerrado normalmente. (2) Cancelar durante um passo com administrador **não interrompe o ajudante**: o passo termina e entra na conta; o motor vê o pedido logo em seguida e não começa o passo seguinte (os que faltam saem como `cancelado`). A tela deve dizer "para depois deste passo". (3) Para a tarefa 9: o instalador coloca `varrebit-ajudante.exe` na mesma pasta do app em Program Files.
- **Apagar `Windows\Temp` com administrador sem corrida de atalho:** o ajudante não apaga por caminho. Abre cada pasta e arquivo por handle sem seguir atalho (ponto de reparse é pulado), lê tipo, idade e tamanho do próprio handle, confere que o caminho final está dentro de `Windows\Temp`, mantém cada pasta aberta sem permitir renomear/apagar enquanto trabalha nela e apaga pelo handle. Subpastas continuam sendo limpas (pasta só sai se ficou vazia e já era velha); arquivo com mais de um link duro fica. Código em `src-tauri/src/ajudante/seguro.rs`. `Program Files` (que decide se o ajudante é confiável) vem das pastas conhecidas do Windows, não de variável de ambiente. `religar_hibernacao` reserva a vaga da operação durante a chamada (limpeza, análise ou outro religar nesse meio recebem `ja_existe_operacao_em_andamento`).
- **Limites conhecidos da limpeza de `Windows\Temp` com administrador:** (a) uma pasta que outro programa mantém aberta sem permitir apagar/renomear (sem `FILE_SHARE_DELETE`) é pulada junto com o conteúdo velho dela; fica para a próxima limpeza. (b) Um nome com UTF-16 inválido (par substituto solto) nunca é apagado, porque o caminho é convertido com perda. Nos dois casos o erro é para o lado seguro: nada é apagado a mais.
- **CI:** o job `sondagem-windows` só informa admin, UAC, unidades C: e D: e `LongPathsEnabled` do runner, sem variáveis de ambiente.

## Atualização do app

A tela não fala com a internet nem com o plugin de atualização: só com os dois comandos e o evento abaixo.

| Comando | Entrada | Saída |
|---|---|---|
| `procurar_atualizacao` | `{ automatica }` | `EstadoAtualizacao` |
| `instalar_atualizacao` | , | , (o app fecha, instala e reabre sozinho) |

`EstadoAtualizacao`: `{ situacao, versao_atual, versao_nova?, novidades? }`, com `situacao` em `em_dia`, `disponivel` ou `erro`. `versao_nova` e `novidades` só existem em `disponivel`.

- `automatica: true` é a procura ao abrir o app: vai à internet no máximo uma vez por dia; antes disso devolve o último resultado guardado (só `em_dia` e `disponivel` são guardados; `erro` não conta como procura do dia). `automatica: false` é o botão: procura na hora.
- `situacao: "erro"` (sem internet, por exemplo): na procura automática a tela não mostra nada; no botão, "Não consegui verificar agora".
- `novidades` é texto de fora do app: mostrar como texto puro, nunca como HTML ou link clicável.
- `instalar_atualizacao` só é chamada depois do clique da pessoa. Antes de fechar, o Windows pede permissão de administrador.

Evento `progresso_atualizacao`: `{ baixado, total }`, em bytes. `total` pode ser `null` (barra indeterminada).

Erros de `instalar_atualizacao`:

| Código | Quando |
|---|---|
| `atualizacao_bloqueada_por_operacao` | há análise, limpeza ou religar hibernação em andamento |
| `atualizacao_em_andamento` | já há uma instalação em curso. `iniciar_analise`, `limpar` e `religar_hibernacao` também respondem isto enquanto ela durar |
| `atualizacao_indisponivel` | não há versão maior, ou não deu para consultar ou baixar |
| `atualizacao_recusada` | o arquivo baixado não passou nas conferências. Nada foi executado |
| `admin_negado` | a permissão do Windows foi negada. Nada mudou |
