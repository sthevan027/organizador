# Contrato entre a tela e o motor

Fonte em código: `src-tauri/src/contrato.rs` (Rust) e `src/contrato.ts` (TypeScript). Os dois são checados contra os mesmos exemplos em `contrato/exemplos/*.json`. Se este texto e o código divergirem, o código com os testes vale.

## Regras gerais

1. **A tela manda só códigos, nunca caminhos.** O único campo com caminho é `sub_itens[].caminho_exibicao`, que vai do motor para a tela só para exibição. Nenhum pedido da tela tem campo de caminho.
2. **O motor manda códigos, a tela traduz.** Erros, bloqueios, motivos de listagem e motivos de pulo são códigos em `snake_case`. Não há `mensagem` em nenhum tipo.
3. **Datas** em RFC 3339 UTC. **Tamanhos** em bytes inteiros.
4. **Uma operação por vez** (análise ou limpeza). Outra tentativa dá `ja_existe_operacao_em_andamento`.
5. **A análise vale 30 minutos** (`valida_ate`) e serve para uma limpeza só.
6. **Nada é apagado nesta etapa.** Todos os comandos respondem `nao_implementado`, com validação onde há validador.
7. Repositório público: exemplos sem caminho pessoal (`C:\Exemplo\...` apenas).

## Unidade de limpeza e sub-itens

`limpar` e `previa_limpeza` recebem **unidades**:

- um item **sem** sub-itens (`temporarios_usuario`), ou
- um **sub-item** (`downloads_antigos_01`).

Itens com `sub_itens` (downloads, restos de programas, pastas de compilação, `node_modules`) nunca vêm marcados e o código do item **não vale** (`item_tem_sub_itens`). `tamanho_bytes` e `quantidade_arquivos` do item são a soma dos sub-itens. Códigos são únicos na análise inteira.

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

**Item bloqueado não pode ser marcado.** A tela desativa a caixa e mostra o botão "verificar de novo" (`verificar_item`). O motor também confere de novo na hora de apagar.

## Comandos

| Comando | Entrada | Saída | Efeito |
|---|---|---|---|
| `iniciar_analise` | , | `{ analise_id }` | só lê |
| `resultado_analise` | `analise_id` | `Analise` | só lê |
| `verificar_item` | `analise_id`, `codigo` | `Item` atualizado | só lê; confere o bloqueio de novo |
| `previa_limpeza` | `{ analise_id, codigos }` | `PreviaLimpeza` | só calcula; totais vêm do motor |
| `limpar` | `{ analise_id, codigos, confirmacao }` | `{ limpeza_id }` | apaga (etapa 5) |
| `resultado_limpeza` | `limpeza_id` | `ResultadoLimpeza` | só lê; também detalha o histórico |
| `cancelar` | `operacao_id` | `{ operacao_id, estado }` | |
| `operacao_atual` | , | `OperacaoAtual` ou `null` | retomar depois de recarregar |
| `historico` | `{ pagina, por_pagina }` | `PaginaHistorico` | só lê |
| `aviso_semanal` | `ConfigAvisoSemanal` | `EstadoAvisoSemanal` | agenda |
| `ler_aviso_semanal` | , | `EstadoAvisoSemanal` | só lê |
| `executar_acao_item` | `{ analise_id, codigo, acao }` | , | só `abrir_desinstalar`, lista fixa |

### `limpar`: o que é recusado, em ordem

`nenhum_item_selecionado`, `confirmacao_ausente`, `analise_nao_encontrada`, `analise_expirada`, depois por código: `item_desconhecido`, `item_nao_limpavel` (grupo `so_para_saber`), `item_tem_sub_itens`, `item_bloqueado`; por fim `confirmacao_divergente` se `bytes_exibidos` não for a soma das unidades (cada código conta uma vez).

### Ordem da Lixeira em `limpar`

O item "Lixeira" (esvaziar a Lixeira, sem volta) pode vir junto com itens de destino `lixeira` (downloads, restos de programas), que têm volta. Para não perder de vez o que a tela prometeu que dá para recuperar:

1. **A Lixeira é sempre esvaziada antes de qualquer item ser enviado para ela**, seja qual for a ordem dos `codigos` no pedido. O motor ordena; a tela não precisa cuidar disso.
2. **Conferência logo antes de esvaziar:** se a Lixeira mudou depois da análise (entrou algo que a pessoa não viu), o motor **não a esvazia**. Pula o item "Lixeira" com o motivo `mudou_desde_analise` (o mesmo código já usado nos outros itens; não há código novo) e a tela pede para analisar de novo. O esvaziamento, quando acontece, continua vindo antes de qualquer envio para a Lixeira na mesma limpeza.
3. Se esvaziar falhar ou for cancelado, o motor **não tenta de novo** no fim da mesma limpeza. O item "Lixeira" vai para `erros` (ou `pulados` com `cancelado`) e os itens de destino `lixeira` seguem normalmente.
4. Vale também com a Lixeira só no pedido ou sem ela: sem o item "Lixeira", nada é esvaziado.

### Regra do instantâneo

`limpar` apaga **somente o que foi mostrado e confirmado**: o que estava no instantâneo da análise. Arquivo novo que apareceu depois fica de fora. Se um item mudou desde a análise, é pulado com `mudou_desde_analise`. Uma pasta só é removida se ficar vazia. O mesmo vale dentro de cada pasta: arquivo que surgiu depois da análise **não é apagado e não entra na soma** do resultado; o item fica com `mudou_desde_analise` quando a diferença impede de apagar só o que foi mostrado. Na hora de apagar o motor confere de novo (bloqueio, uso, atalhos) e pula com um `MotivoPulo`.

### `executar_acao_item`

Lista fixa: hoje só `abrir_desinstalar` (abre a tela de desinstalar programas do Windows), e só em itens que a trazem em `acao`. Fora disso: `acao_nao_permitida`. Itens `so_para_saber` são recusados em `limpar`.

## Lixeira e espaço liberado

Cada item tem `destino`. A Lixeira não libera espaço até ser esvaziada, por isso resultado e histórico separam:

- `bytes_liberados`: espaço liberado de verdade (destino `definitivo`);
- `bytes_enviados_lixeira`: movido para a Lixeira (destino `lixeira`).

Em cada `ItemApagado`, `lixeira` implica `bytes_liberados == 0` e `definitivo` implica `bytes_enviados_lixeira == 0`. Os totais do resultado são a soma da lista. A prévia traz `bytes_total = bytes_para_lixeira + bytes_definitivos`, e `bytes_total` é o `bytes_exibidos` do pedido.

## Eventos

Um canal por tipo de operação, sempre com `operacao_id` (o `analise_id` ou o `limpeza_id`). No máximo 10 por segundo; o último tem estado final.

| Evento | Payload |
|---|---|
| `analise:progresso` | `operacao_id`, `estado`, `item_atual`, `itens_concluidos`, `itens_total` (pode ser `null`), `bytes_encontrados`, `erro` |
| `limpeza:progresso` | igual, com `bytes_liberados` e `bytes_enviados_lixeira` no lugar de `bytes_encontrados` |

`itens_total` nulo: barra indeterminada. O percentual é calculado pela tela. Estados: `em_andamento`, `cancelando`, `concluida`, `cancelada`, `falhou`.

## Histórico e aviso semanal

- `PaginaHistorico`: `pagina`, `por_pagina`, `total`, `total_paginas`, `local` (`d` ou `pasta_do_app`), `limpezas`. Cada resumo traz `bytes_liberados`, `bytes_enviados_lixeira`, `itens_apagados`, `itens_pulados`, `itens_com_erro`. Detalhes: `resultado_limpeza(limpeza_id)`.
- `EstadoAvisoSemanal`: `config`, `agendamento_ativo` (falso com `ligado` verdadeiro = agendamento falhou), `proxima_execucao`, `ultimo_resultado`.

## Códigos de erro e nomes usados na tela

| Código | Nome em `organizador-telas.md` |
|---|---|
| `analise_expirada` | ANALISE_EXPIRADA |
| `ja_existe_operacao_em_andamento` | LIMPEZA_EM_ANDAMENTO |
| `item_desconhecido` | ITEM_FORA_DA_LISTA |
| `admin_negado` | ADMIN_NEGADO |
| `sem_permissao` | SEM_PERMISSAO |
| `disco_ausente` | DISCO_AUSENTE |
| `operacao_cancelada` e estado `cancelada` | CANCELADO |

`NAVEGADOR_ABERTO` e `EM_USO` não são erros de comando: são códigos de bloqueio e de pulo. Também existem: `analise_nao_encontrada`, `analise_em_andamento`, `analise_ja_usada`, `operacao_nao_encontrada`, `nenhum_item_selecionado`, `confirmacao_ausente`, `confirmacao_divergente`, `item_nao_limpavel`, `item_tem_sub_itens`, `item_bloqueado`, `acao_nao_permitida`, `historico_indisponivel`, `pagina_invalida`, `configuracao_invalida`, `agendamento_falhou`, `nao_implementado`, `interno`.

## Campos pedidos pela tela

Cobertos: todos os P1 e os P2 da seção 6 de `organizador-telas.md`, com `valida_ate` no papel de `expira_em`. **Fora desta etapa (P3):** abrir a análise a partir do aviso, versão do contrato e do motor, contagem de arquivos anulável.

## Notas de desenho para as próximas etapas

- **Aviso semanal:** fica só no Agendador de Tarefas do Windows, criado pelo app quando a pessoa liga o aviso e removido quando desliga. O app **não** usa a chave `Run` do Registro nem pasta Inicializar (o Defender trata isso como persistência). `agendamento_ativo` e o erro `agendamento_falhou` refletem esse agendamento.
- **Testes da Etapa 3:** o motor, no build de teste, exige uma raiz de teste e aborta se ela faltar. Esse desvio existe só no build de teste (`cfg(test)` ou recurso de teste) e nunca no app final. Não faz parte do contrato com a tela.
- **CI:** o job `sondagem-windows` só informa admin, UAC, unidades C: e D: e `LongPathsEnabled` do runner, sem variáveis de ambiente.
