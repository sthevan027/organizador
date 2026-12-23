// Espelho em TypeScript de src-tauri/src/contrato.rs. Descrição: docs/contrato.md.
// A tela manda só códigos, nunca caminhos. O motor manda códigos (erro,
// bloqueio, motivo); a tela traduz para português.

export const VALIDADE_ANALISE_MINUTOS = 30;
export const POR_PAGINA_PADRAO = 20;
export const POR_PAGINA_MAXIMO = 100;
export const EVENTO_PROGRESSO_ANALISE = "analise:progresso";
export const EVENTO_PROGRESSO_LIMPEZA = "limpeza:progresso";
/** Sem payload: o app já estava aberto e a pessoa clicou no aviso semanal. */
export const EVENTO_ABERTO_PELO_AVISO = "aberto_pelo_aviso";
export const EVENTO_PROGRESSO_ATUALIZACAO = "progresso_atualizacao";

export type IdOperacao = string;
export type CodigoItem = string;

export type Grupo = "seguro" | "voce_decide" | "so_para_saber";
export type Destino = "lixeira" | "definitivo";
export type EstadoItem = "disponivel" | "bloqueado" | "precisa_admin";
export type CodigoBloqueio =
  | "navegador_aberto"
  | "programa_em_uso"
  | "sem_permissao"
  | "admin_negado";
export type MotivoListagem =
  | "mais_de_7_dias"
  | "mais_de_30_dias"
  | "sem_uso_ha_90_dias"
  | "projeto_parado_ha_60_dias"
  | "programa_nao_encontrado"
  | "pasta_de_compilacao"
  | "cache_refeito_sozinho"
  | "maior_programa_instalado"
  | "pasta_grande";
export type AcaoItem = "abrir_desinstalar";

export interface Bloqueio {
  codigo: CodigoBloqueio;
}

/** Arquivo ou pasta que a pessoa escolhe um a um. */
export interface SubItem {
  codigo: CodigoItem;
  nome: string;
  /** Só para exibir. A tela nunca devolve caminho ao motor. */
  caminho_exibicao: string | null;
  tamanho_bytes: number;
  tamanho_estimado: boolean;
  quantidade_arquivos: number;
  bloqueio: Bloqueio | null;
}

export interface Item {
  codigo: CodigoItem;
  nome: string;
  explicacao: string;
  motivo_listagem: MotivoListagem | null;
  grupo: Grupo;
  estado: EstadoItem;
  /** `null` só no grupo `so_para_saber`. */
  destino: Destino | null;
  tamanho_bytes: number;
  tamanho_estimado: boolean;
  quantidade_arquivos: number;
  precisa_admin: boolean;
  vem_marcado: boolean;
  bloqueio: Bloqueio | null;
  acao: AcaoItem | null;
  ultimo_uso: string | null;
  ultimo_uso_confiavel: boolean;
  /** Quando não está vazia, o código do item não vale em `limpar`: só os dos sub-itens. */
  sub_itens: SubItem[];
}

export interface Analise {
  analise_id: IdOperacao;
  criada_em: string;
  valida_ate: string;
  itens: Item[];
}

export type TipoOperacao = "analise" | "limpeza";
export type EstadoOperacao =
  | "em_andamento"
  | "cancelando"
  | "concluida"
  | "cancelada"
  | "falhou";

export interface ProgressoAnalise {
  operacao_id: IdOperacao;
  estado: EstadoOperacao;
  item_atual: CodigoItem | null;
  itens_concluidos: number;
  /** `null` quando o motor ainda não sabe o total (barra indeterminada). */
  itens_total: number | null;
  bytes_encontrados: number;
  erro: CodigoErro | null;
}

export interface ProgressoLimpeza {
  operacao_id: IdOperacao;
  estado: EstadoOperacao;
  item_atual: CodigoItem | null;
  itens_concluidos: number;
  itens_total: number | null;
  /** Espaço realmente liberado até agora. */
  bytes_liberados: number;
  /** Movido para a Lixeira até agora (não libera espaço). */
  bytes_enviados_lixeira: number;
  erro: CodigoErro | null;
}

export interface OperacaoAtual {
  operacao_id: IdOperacao;
  tipo: TipoOperacao;
  estado: EstadoOperacao;
  /** Na análise é igual a `operacao_id`; na limpeza é a análise usada. */
  analise_id: IdOperacao;
}

export interface PedidoAcaoItem {
  analise_id: IdOperacao;
  codigo: CodigoItem;
  acao: AcaoItem;
}

export interface RespostaIniciarAnalise {
  analise_id: IdOperacao;
}
export interface RespostaCancelar {
  operacao_id: IdOperacao;
  estado: EstadoOperacao;
}

export interface Confirmacao {
  confirmado: boolean;
  bytes_exibidos: number;
}
export interface PedidoLimpeza {
  analise_id: IdOperacao;
  /** O `previa_id` da prévia que a pessoa está vendo. */
  previa_id: string;
  codigos: CodigoItem[];
  confirmacao: Confirmacao;
}
export interface PedidoPrevia {
  analise_id: IdOperacao;
  codigos: CodigoItem[];
}
export interface ItemPrevia {
  codigo: CodigoItem;
  item_pai: CodigoItem | null;
  nome: string;
  destino: Destino;
  tamanho_bytes: number;
  tamanho_estimado: boolean;
  precisa_admin: boolean;
  sera_pulado: MotivoPulo | null;
}
export interface PreviaLimpeza {
  analise_id: IdOperacao;
  /** Novo a cada chamada. Vale uma vez e vence com a análise. */
  previa_id: string;
  /** Só o que NÃO será pulado. É o `bytes_exibidos` do pedido. */
  bytes_total: number;
  bytes_para_lixeira: number;
  bytes_definitivos: number;
  /** Soma dos itens com `sera_pulado`. Fica fora de `bytes_total`. */
  bytes_pulados: number;
  itens: ItemPrevia[];
  com_admin: CodigoItem[];
}
export interface RespostaLimpar {
  limpeza_id: IdOperacao;
}

export type MotivoPulo =
  | "em_uso"
  | "recente"
  | "atalho_para_fora"
  | "mudou_desde_analise"
  | "sem_permissao"
  | "admin_negado"
  | "navegador_aberto"
  | "cancelado"
  | "nao_eh_de_projeto"
  | "ja_nao_existe"
  | "lixeira_recusou"
  | "nao_cabe_na_lixeira"
  | "resultado_incerto";

/** O mesmo código pode estar em `apagados` e em `pulados` (item limpo em parte). */
export interface ItemApagado {
  codigo: CodigoItem;
  item_pai: CodigoItem | null;
  /** Nome real só na limpeza recém-feita (em memória). No histórico lido de volta é o nome do item pai. */
  nome: string;
  destino: Destino;
  arquivos_apagados: number;
  bytes_liberados: number;
  bytes_enviados_lixeira: number;
  /** `true` só quando o plano era a Lixeira e o item sumiu sem chegar lá. Exige `destino` "definitivo"; os bytes entram em `bytes_liberados`. */
  sem_lixeira: boolean;
}
export interface ItemPulado {
  codigo: CodigoItem;
  item_pai: CodigoItem | null;
  /** Nome real só na limpeza recém-feita (em memória). No histórico lido de volta é o nome do item pai. */
  nome: string;
  motivo: MotivoPulo;
  arquivos_pulados: number;
  /** O que ficou. Em item limpo em parte, só a parte que ficou. */
  bytes_nao_apagados: number;
}
export interface ErroItem {
  codigo: CodigoItem;
  item_pai: CodigoItem | null;
  /** Nome real só na limpeza recém-feita (em memória). No histórico lido de volta é o nome do item pai. */
  nome: string;
  erro: CodigoErro;
  /** Tamanho do que ficou por causa do erro. */
  bytes_nao_apagados: number;
}
export interface ResultadoLimpeza {
  limpeza_id: IdOperacao;
  analise_id: IdOperacao;
  estado: EstadoOperacao;
  iniciada_em: string;
  terminada_em: string;
  bytes_anunciados: number;
  bytes_liberados: number;
  bytes_enviados_lixeira: number;
  /** Soma de `bytes_nao_apagados` de `pulados` e `erros`. */
  bytes_nao_apagados: number;
  apagados: ItemApagado[];
  pulados: ItemPulado[];
  erros: ErroItem[];
}

export interface PedidoHistorico {
  pagina: number;
  por_pagina: number | null;
}
export interface ResumoLimpeza {
  limpeza_id: IdOperacao;
  estado: EstadoOperacao;
  iniciada_em: string;
  terminada_em: string;
  bytes_liberados: number;
  bytes_enviados_lixeira: number;
  itens_apagados: number;
  itens_pulados: number;
  itens_com_erro: number;
  /** Itens apagados sem passar pela Lixeira (`sem_lixeira`). */
  itens_sem_lixeira: number;
}
export type LocalHistorico = "d" | "pasta_do_app";
export interface PaginaHistorico {
  pagina: number;
  por_pagina: number;
  total: number;
  total_paginas: number;
  local: LocalHistorico;
  limpezas: ResumoLimpeza[];
}

export type DiaSemana =
  | "segunda"
  | "terca"
  | "quarta"
  | "quinta"
  | "sexta"
  | "sabado"
  | "domingo";
export interface ConfigAvisoSemanal {
  ligado: boolean;
  dia: DiaSemana;
  hora: number;
  minuto: number;
}
export interface UltimoAviso {
  executado_em: string;
  estado: EstadoOperacao;
  bytes_encontrados: number;
}
export interface EstadoAvisoSemanal {
  config: ConfigAvisoSemanal;
  agendamento_ativo: boolean;
  proxima_execucao: string | null;
  ultimo_resultado: UltimoAviso | null;
}

export type CodigoErro =
  | "analise_nao_encontrada"
  | "analise_expirada"
  | "analise_em_andamento"
  | "analise_ja_usada"
  | "operacao_nao_encontrada"
  | "operacao_cancelada"
  | "ja_existe_operacao_em_andamento"
  | "limpeza_em_andamento"
  | "nenhum_item_selecionado"
  | "confirmacao_ausente"
  | "confirmacao_divergente"
  | "previa_invalida"
  | "item_desconhecido"
  | "item_nao_limpavel"
  | "item_tem_sub_itens"
  | "item_bloqueado"
  | "acao_nao_permitida"
  | "admin_negado"
  | "resultado_incerto"
  | "sem_permissao"
  | "disco_ausente"
  | "historico_indisponivel"
  | "pagina_invalida"
  | "configuracao_invalida"
  | "agendamento_falhou"
  | "nao_implementado"
  | "atualizacao_bloqueada_por_operacao"
  | "atualizacao_em_andamento"
  | "atualizacao_indisponivel"
  | "atualizacao_recusada"
  | "interno";

export interface ErroContrato {
  codigo: CodigoErro;
  item: CodigoItem | null;
}

// ---------------------------------------------------------------------------
// Atualização do app
// ---------------------------------------------------------------------------

export interface EstadoAtualizacao {
  situacao: "em_dia" | "disponivel" | "erro";
  versao_atual: string;
  /** Só em `disponivel`. */
  versao_nova?: string | null;
  /** Só em `disponivel`. Texto de fora do app: mostrar sempre como texto puro. */
  novidades?: string | null;
}

export interface ProgressoAtualizacao {
  baixado: number;
  total: number | null;
}

// ---------------------------------------------------------------------------
// Ajudantes
// ---------------------------------------------------------------------------

export const ESTADOS_FINAIS: readonly EstadoOperacao[] = ["concluida", "cancelada", "falhou"];

export function ehEstadoFinal(estado: EstadoOperacao): boolean {
  return ESTADOS_FINAIS.includes(estado);
}

export function codigoItemValido(codigo: string): boolean {
  return /^[a-z0-9_]{1,64}$/.test(codigo);
}

/** A análise só serve para limpar até `valida_ate`. */
export function analiseExpirou(analise: Pick<Analise, "valida_ate">, agora: Date = new Date()): boolean {
  return agora.getTime() >= new Date(analise.valida_ate).getTime();
}

/** Sub-item que a tela deixa marcar: sem bloqueio próprio. */
export function subItemPodeSerMarcado(sub: SubItem): boolean {
  return sub.bloqueio === null;
}

/**
 * Item que tem algo para marcar: não é "só para saber", não está bloqueado e,
 * se tem sub-itens, pelo menos um deles está livre.
 */
export function itemPodeSerMarcado(item: Item): boolean {
  if (item.grupo === "so_para_saber" || item.bloqueio !== null) return false;
  return item.sub_itens.length === 0 || item.sub_itens.some(subItemPodeSerMarcado);
}

/** Tamanho de uma unidade de limpeza: um item sem sub-itens ou um sub-item. */
export function tamanhoDaUnidade(analise: Analise, codigo: CodigoItem): number | null {
  for (const item of analise.itens) {
    if (item.codigo === codigo) return item.sub_itens.length === 0 ? item.tamanho_bytes : null;
    const sub = item.sub_itens.find((s) => s.codigo === codigo);
    if (sub) return sub.tamanho_bytes;
  }
  return null;
}

/** Total que a tela mostra enquanto marca. A confirmação usa `previa_limpeza`. */
export function totalSelecionado(analise: Analise, codigos: readonly CodigoItem[]): number {
  let soma = 0;
  for (const codigo of new Set(codigos)) soma += tamanhoDaUnidade(analise, codigo) ?? 0;
  return soma;
}

/** Itens que já vêm marcados (só do grupo seguro, sem bloqueio e sem sub-itens). */
export function codigosMarcadosDeInicio(analise: Analise): CodigoItem[] {
  return analise.itens.filter((i) => i.vem_marcado).map((i) => i.codigo);
}

// ---------------------------------------------------------------------------
// Guardas de tipo (para checar o que vem do motor)
// ---------------------------------------------------------------------------

type Obj = Record<string, unknown>;
const ehObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const ehTexto = (v: unknown): v is string => typeof v === "string";
const ehNumero = (v: unknown): v is number =>
  typeof v === "number" && Number.isSafeInteger(v) && v >= 0;
const ehBool = (v: unknown): v is boolean => typeof v === "boolean";
const emLista = <T extends string>(lista: readonly T[], v: unknown): v is T =>
  typeof v === "string" && (lista as readonly string[]).includes(v);
const textoOuNulo = (v: unknown): boolean => v === null || ehTexto(v);
const dataValida = (v: unknown): boolean => ehTexto(v) && !Number.isNaN(Date.parse(v));
const listaDe = (v: unknown, ok: (x: unknown) => boolean): boolean => Array.isArray(v) && v.every(ok);

const GRUPOS: readonly Grupo[] = ["seguro", "voce_decide", "so_para_saber"];
const DESTINOS: readonly Destino[] = ["lixeira", "definitivo"];
const ESTADOS_ITEM: readonly EstadoItem[] = ["disponivel", "bloqueado", "precisa_admin"];
const BLOQUEIOS: readonly CodigoBloqueio[] = [
  "navegador_aberto",
  "programa_em_uso",
  "sem_permissao",
  "admin_negado",
];
const MOTIVOS_LISTAGEM: readonly MotivoListagem[] = [
  "mais_de_7_dias",
  "mais_de_30_dias",
  "sem_uso_ha_90_dias",
  "projeto_parado_ha_60_dias",
  "programa_nao_encontrado",
  "pasta_de_compilacao",
  "cache_refeito_sozinho",
  "maior_programa_instalado",
  "pasta_grande",
];
const ACOES: readonly AcaoItem[] = ["abrir_desinstalar"];
const LOCAIS: readonly LocalHistorico[] = ["d", "pasta_do_app"];
const TIPOS: readonly TipoOperacao[] = ["analise", "limpeza"];
const ESTADOS: readonly EstadoOperacao[] = [
  "em_andamento",
  "cancelando",
  "concluida",
  "cancelada",
  "falhou",
];
const MOTIVOS: readonly MotivoPulo[] = [
  "em_uso",
  "recente",
  "atalho_para_fora",
  "mudou_desde_analise",
  "sem_permissao",
  "admin_negado",
  "navegador_aberto",
  "cancelado",
  "nao_eh_de_projeto",
  "ja_nao_existe",
  "lixeira_recusou",
  "nao_cabe_na_lixeira",
  "resultado_incerto",
];
const DIAS: readonly DiaSemana[] = [
  "segunda",
  "terca",
  "quarta",
  "quinta",
  "sexta",
  "sabado",
  "domingo",
];
export const CODIGOS_ERRO: readonly CodigoErro[] = [
  "analise_nao_encontrada",
  "analise_expirada",
  "analise_em_andamento",
  "analise_ja_usada",
  "operacao_nao_encontrada",
  "operacao_cancelada",
  "ja_existe_operacao_em_andamento",
  "limpeza_em_andamento",
  "nenhum_item_selecionado",
  "confirmacao_ausente",
  "confirmacao_divergente",
  "previa_invalida",
  "item_desconhecido",
  "item_nao_limpavel",
  "item_tem_sub_itens",
  "item_bloqueado",
  "acao_nao_permitida",
  "admin_negado",
  "resultado_incerto",
  "sem_permissao",
  "disco_ausente",
  "historico_indisponivel",
  "pagina_invalida",
  "configuracao_invalida",
  "agendamento_falhou",
  "nao_implementado",
  "atualizacao_bloqueada_por_operacao",
  "atualizacao_em_andamento",
  "atualizacao_indisponivel",
  "atualizacao_recusada",
  "interno",
];

const ehBloqueioOuNulo = (v: unknown): boolean =>
  v === null || (ehObj(v) && emLista(BLOQUEIOS, v.codigo));
const numeroOuNulo = (v: unknown): boolean => v === null || ehNumero(v);
const codigoOuNulo = (v: unknown): boolean => v === null || (ehTexto(v) && codigoItemValido(v));

export function ehSubItem(v: unknown): v is SubItem {
  return (
    ehObj(v) &&
    ehTexto(v.codigo) &&
    codigoItemValido(v.codigo) &&
    ehTexto(v.nome) &&
    textoOuNulo(v.caminho_exibicao) &&
    ehNumero(v.tamanho_bytes) &&
    ehBool(v.tamanho_estimado) &&
    ehNumero(v.quantidade_arquivos) &&
    ehBloqueioOuNulo(v.bloqueio)
  );
}

export function ehItem(v: unknown): v is Item {
  if (
    !(
      ehObj(v) &&
      ehTexto(v.codigo) &&
      codigoItemValido(v.codigo) &&
      ehTexto(v.nome) &&
      ehTexto(v.explicacao) &&
      (v.motivo_listagem === null || emLista(MOTIVOS_LISTAGEM, v.motivo_listagem)) &&
      emLista(GRUPOS, v.grupo) &&
      emLista(ESTADOS_ITEM, v.estado) &&
      (v.destino === null || emLista(DESTINOS, v.destino)) &&
      ehNumero(v.tamanho_bytes) &&
      ehBool(v.tamanho_estimado) &&
      ehNumero(v.quantidade_arquivos) &&
      ehBool(v.precisa_admin) &&
      ehBool(v.vem_marcado) &&
      ehBloqueioOuNulo(v.bloqueio) &&
      (v.acao === null || emLista(ACOES, v.acao)) &&
      (v.ultimo_uso === null || dataValida(v.ultimo_uso)) &&
      ehBool(v.ultimo_uso_confiavel) &&
      listaDe(v.sub_itens, ehSubItem)
    )
  ) {
    return false;
  }
  const subs = v.sub_itens as SubItem[];
  const estadoCerto =
    v.estado === "bloqueado"
      ? v.bloqueio !== null
      : v.bloqueio === null && (v.estado === "precisa_admin") === v.precisa_admin;
  const somaOk =
    subs.length === 0 ||
    (v.tamanho_bytes === subs.reduce((s, x) => s + x.tamanho_bytes, 0) &&
      v.quantidade_arquivos === subs.reduce((s, x) => s + x.quantidade_arquivos, 0));
  return (
    estadoCerto &&
    somaOk &&
    (v.vem_marcado === false ||
      (v.grupo === "seguro" && v.bloqueio === null && subs.length === 0)) &&
    (v.destino === null) === (v.grupo === "so_para_saber") &&
    (v.acao === null || v.grupo === "so_para_saber") &&
    (v.ultimo_uso !== null || v.ultimo_uso_confiavel === false) &&
    (v.grupo !== "so_para_saber" || subs.length === 0)
  );
}

export function ehAnalise(v: unknown): v is Analise {
  if (
    !(
      ehObj(v) &&
      ehTexto(v.analise_id) &&
      dataValida(v.criada_em) &&
      dataValida(v.valida_ate) &&
      new Date(v.valida_ate as string).getTime() - new Date(v.criada_em as string).getTime() ===
        VALIDADE_ANALISE_MINUTOS * 60_000 &&
      listaDe(v.itens, ehItem)
    )
  ) {
    return false;
  }
  // Nenhum código se repete, nem entre item e sub-item.
  const codigos = (v.itens as Item[]).flatMap((i) => [i.codigo, ...i.sub_itens.map((s) => s.codigo)]);
  return new Set(codigos).size === codigos.length;
}

const ehProgressoComum = (v: Obj): boolean =>
  ehTexto(v.operacao_id) &&
  emLista(ESTADOS, v.estado) &&
  codigoOuNulo(v.item_atual) &&
  ehNumero(v.itens_concluidos) &&
  numeroOuNulo(v.itens_total) &&
  (v.erro === null || emLista(CODIGOS_ERRO, v.erro));

export function ehProgressoAnalise(v: unknown): v is ProgressoAnalise {
  return ehObj(v) && ehProgressoComum(v) && ehNumero(v.bytes_encontrados);
}

export function ehProgressoLimpeza(v: unknown): v is ProgressoLimpeza {
  return (
    ehObj(v) &&
    ehProgressoComum(v) &&
    ehNumero(v.bytes_liberados) &&
    ehNumero(v.bytes_enviados_lixeira)
  );
}

export function ehOperacaoAtual(v: unknown): v is OperacaoAtual {
  return (
    ehObj(v) &&
    ehTexto(v.operacao_id) &&
    emLista(TIPOS, v.tipo) &&
    ehTexto(v.analise_id) &&
    (v.estado === "em_andamento" || v.estado === "cancelando")
  );
}

export function ehPedidoLimpeza(v: unknown): v is PedidoLimpeza {
  return (
    ehObj(v) &&
    ehTexto(v.analise_id) &&
    ehTexto(v.previa_id) &&
    listaDe(v.codigos, (c) => ehTexto(c) && codigoItemValido(c)) &&
    ehObj(v.confirmacao) &&
    ehBool(v.confirmacao.confirmado) &&
    ehNumero(v.confirmacao.bytes_exibidos)
  );
}

function totaisDaPreviaFecham(p: PreviaLimpeza): boolean {
  const soma = (pulado: boolean, destino: Destino | null) =>
    p.itens
      .filter((i) => (i.sera_pulado !== null) === pulado)
      .filter((i) => destino === null || i.destino === destino)
      .reduce((s, i) => s + i.tamanho_bytes, 0);
  return (
    p.bytes_para_lixeira === soma(false, "lixeira") &&
    p.bytes_definitivos === soma(false, "definitivo") &&
    p.bytes_pulados === soma(true, null)
  );
}

export function ehPreviaLimpeza(v: unknown): v is PreviaLimpeza {
  return (
    ehObj(v) &&
    ehTexto(v.analise_id) &&
    ehTexto(v.previa_id) &&
    ehNumero(v.bytes_total) &&
    ehNumero(v.bytes_para_lixeira) &&
    ehNumero(v.bytes_definitivos) &&
    ehNumero(v.bytes_pulados) &&
    v.bytes_total === v.bytes_para_lixeira + v.bytes_definitivos &&
    listaDe(
      v.itens,
      (x) =>
        ehObj(x) &&
        ehTexto(x.codigo) &&
        codigoOuNulo(x.item_pai) &&
        ehTexto(x.nome) &&
        emLista(DESTINOS, x.destino) &&
        ehNumero(x.tamanho_bytes) &&
        ehBool(x.tamanho_estimado) &&
        ehBool(x.precisa_admin) &&
        (x.sera_pulado === null || emLista(MOTIVOS, x.sera_pulado)),
    ) &&
    listaDe(v.com_admin, (c) => ehTexto(c) && codigoItemValido(c)) &&
    totaisDaPreviaFecham(v as unknown as PreviaLimpeza)
  );
}

export function ehResultadoLimpeza(v: unknown): v is ResultadoLimpeza {
  if (
    !(
      ehObj(v) &&
      ehTexto(v.limpeza_id) &&
      ehTexto(v.analise_id) &&
      emLista(ESTADOS, v.estado) &&
      ehEstadoFinal(v.estado as EstadoOperacao) &&
      dataValida(v.iniciada_em) &&
      dataValida(v.terminada_em) &&
      ehNumero(v.bytes_anunciados) &&
      ehNumero(v.bytes_liberados) &&
      ehNumero(v.bytes_enviados_lixeira) &&
      ehNumero(v.bytes_nao_apagados) &&
      listaDe(
        v.apagados,
        (x) =>
          ehObj(x) &&
          ehTexto(x.codigo) &&
          codigoOuNulo(x.item_pai) &&
          ehTexto(x.nome) &&
          emLista(DESTINOS, x.destino) &&
          ehNumero(x.arquivos_apagados) &&
          ehNumero(x.bytes_liberados) &&
          ehNumero(x.bytes_enviados_lixeira) &&
          typeof x.sem_lixeira === "boolean" &&
          (x.sem_lixeira ? x.destino === "definitivo" : true) &&
          (x.destino === "lixeira" ? x.bytes_liberados === 0 : x.bytes_enviados_lixeira === 0),
      ) &&
      listaDe(
        v.pulados,
        (x) =>
          ehObj(x) &&
          ehTexto(x.codigo) &&
          codigoOuNulo(x.item_pai) &&
          ehTexto(x.nome) &&
          emLista(MOTIVOS, x.motivo) &&
          ehNumero(x.arquivos_pulados) &&
          ehNumero(x.bytes_nao_apagados),
      ) &&
      listaDe(
        v.erros,
        (x) =>
          ehObj(x) &&
          ehTexto(x.codigo) &&
          codigoOuNulo(x.item_pai) &&
          ehTexto(x.nome) &&
          emLista(CODIGOS_ERRO, x.erro) &&
          ehNumero(x.bytes_nao_apagados),
      )
    )
  ) {
    return false;
  }
  const apagados = v.apagados as ItemApagado[];
  const ficou =
    (v.pulados as ItemPulado[]).reduce((s, p) => s + p.bytes_nao_apagados, 0) +
    (v.erros as ErroItem[]).reduce((s, e) => s + e.bytes_nao_apagados, 0);
  return (
    v.bytes_nao_apagados === ficou &&
    v.bytes_liberados === apagados.reduce((s, a) => s + a.bytes_liberados, 0) &&
    v.bytes_enviados_lixeira === apagados.reduce((s, a) => s + a.bytes_enviados_lixeira, 0)
  );
}

export function ehPaginaHistorico(v: unknown): v is PaginaHistorico {
  return (
    ehObj(v) &&
    ehNumero(v.pagina) &&
    ehNumero(v.por_pagina) &&
    ehNumero(v.total) &&
    ehNumero(v.total_paginas) &&
    emLista(LOCAIS, v.local) &&
    listaDe(
      v.limpezas,
      (x) =>
        ehObj(x) &&
        ehTexto(x.limpeza_id) &&
        emLista(ESTADOS, x.estado) &&
        dataValida(x.iniciada_em) &&
        dataValida(x.terminada_em) &&
        ehNumero(x.bytes_liberados) &&
        ehNumero(x.bytes_enviados_lixeira) &&
        ehNumero(x.itens_apagados) &&
        ehNumero(x.itens_pulados) &&
        ehNumero(x.itens_com_erro) &&
        ehNumero(x.itens_sem_lixeira),
    )
  );
}

export function ehEstadoAvisoSemanal(v: unknown): v is EstadoAvisoSemanal {
  return (
    ehObj(v) &&
    ehObj(v.config) &&
    ehBool(v.config.ligado) &&
    emLista(DIAS, v.config.dia) &&
    ehNumero(v.config.hora) &&
    v.config.hora <= 23 &&
    ehNumero(v.config.minuto) &&
    v.config.minuto <= 59 &&
    ehBool(v.agendamento_ativo) &&
    (v.proxima_execucao === null || dataValida(v.proxima_execucao)) &&
    (v.ultimo_resultado === null ||
      (ehObj(v.ultimo_resultado) &&
        dataValida(v.ultimo_resultado.executado_em) &&
        emLista(ESTADOS, v.ultimo_resultado.estado) &&
        ehNumero(v.ultimo_resultado.bytes_encontrados)))
  );
}

export function ehErroContrato(v: unknown): v is ErroContrato {
  return ehObj(v) && emLista(CODIGOS_ERRO, v.codigo) && textoOuNulo(v.item);
}

export function ehEstadoAtualizacao(v: unknown): v is EstadoAtualizacao {
  if (!ehObj(v) || !ehTexto(v.versao_atual)) return false;
  if (v.novidades !== undefined && !textoOuNulo(v.novidades)) return false;
  if (v.situacao === "disponivel") return ehTexto(v.versao_nova);
  return v.situacao === "em_dia" || v.situacao === "erro";
}
