// Chamadas tipadas aos comandos do motor. Contrato: docs/contrato.md.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  EVENTO_PROGRESSO_ANALISE,
  EVENTO_PROGRESSO_ATUALIZACAO,
  EVENTO_ABERTO_PELO_AVISO,
  EVENTO_PROGRESSO_LIMPEZA,
  type EstadoAtualizacao,
  type ProgressoAtualizacao,
  ehErroContrato,
  type Analise,
  type CodigoItem,
  type ConfigAvisoSemanal,
  type ErroContrato,
  type EstadoAvisoSemanal,
  type IdOperacao,
  type Item,
  type OperacaoAtual,
  type PaginaHistorico,
  type PedidoHistorico,
  type PedidoAcaoItem,
  type PedidoLimpeza,
  type PedidoPrevia,
  type PreviaLimpeza,
  type ProgressoAnalise,
  type ProgressoLimpeza,
  type RespostaCancelar,
  type RespostaIniciarAnalise,
  type RespostaLimpar,
  type ResultadoLimpeza,
} from "./contrato";

/** Qualquer falha vira um `ErroContrato`, para a tela tratar de um jeito só. */
export function comoErroContrato(erro: unknown): ErroContrato {
  if (ehErroContrato(erro)) return erro;
  return { codigo: "interno", item: null };
}

async function chamar<T>(comando: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(comando, args);
  } catch (erro) {
    throw comoErroContrato(erro);
  }
}

export const iniciarAnalise = () => chamar<RespostaIniciarAnalise>("iniciar_analise");
export const resultadoAnalise = (analiseId: IdOperacao) =>
  chamar<Analise>("resultado_analise", { analiseId });
export const verificarItem = (analiseId: IdOperacao, codigo: CodigoItem) =>
  chamar<Item>("verificar_item", { analiseId, codigo });
export const previaLimpeza = (pedido: PedidoPrevia) =>
  chamar<PreviaLimpeza>("previa_limpeza", { pedido });
export const limpar = (pedido: PedidoLimpeza) => chamar<RespostaLimpar>("limpar", { pedido });
export const resultadoLimpeza = (limpezaId: IdOperacao) =>
  chamar<ResultadoLimpeza>("resultado_limpeza", { limpezaId });
export const cancelar = (operacaoId: IdOperacao) =>
  chamar<RespostaCancelar>("cancelar", { operacaoId });
export const operacaoAtual = () => chamar<OperacaoAtual | null>("operacao_atual");
export const historico = (pedido: PedidoHistorico) =>
  chamar<PaginaHistorico>("historico", { pedido });
export const avisoSemanal = (config: ConfigAvisoSemanal) =>
  chamar<EstadoAvisoSemanal>("aviso_semanal", { config });
export const lerAvisoSemanal = () => chamar<EstadoAvisoSemanal>("ler_aviso_semanal");
/** `true` uma única vez: o app foi aberto ao clicar no aviso semanal. */
export const abertoPeloAviso = () => chamar<boolean>("aberto_pelo_aviso");
export const executarAcaoItem = (pedido: PedidoAcaoItem) =>
  chamar<void>("executar_acao_item", { pedido });
/** Liga a hibernação de novo (depois de desligada na limpeza). Pede a permissão do Windows e espera a resposta. */
export const religarHibernacao = () => chamar<void>("religar_hibernacao");

/** `automatica`: ao abrir o app (no máximo uma consulta por dia). */
export const procurarAtualizacao = (automatica: boolean) =>
  chamar<EstadoAtualizacao>("procurar_atualizacao", { automatica });
/** Só depois do clique da pessoa: o app fecha, instala e abre de novo. */
export const instalarAtualizacao = (versao: string) => chamar<void>("instalar_atualizacao", { versao });

export function ouvirProgressoAtualizacao(
  aoReceber: (p: ProgressoAtualizacao) => void,
): Promise<UnlistenFn> {
  return listen<ProgressoAtualizacao>(EVENTO_PROGRESSO_ATUALIZACAO, (e) => aoReceber(e.payload));
}

export function ouvirProgressoAnalise(aoReceber: (p: ProgressoAnalise) => void): Promise<UnlistenFn> {
  return listen<ProgressoAnalise>(EVENTO_PROGRESSO_ANALISE, (e) => aoReceber(e.payload));
}

/** O app já estava aberto e a pessoa clicou no aviso: ir para a análise (sem interromper limpeza). */
export function ouvirAbertoPeloAviso(aoReceber: () => void): Promise<UnlistenFn> {
  return listen(EVENTO_ABERTO_PELO_AVISO, () => aoReceber());
}

export function ouvirProgressoLimpeza(aoReceber: (p: ProgressoLimpeza) => void): Promise<UnlistenFn> {
  return listen<ProgressoLimpeza>(EVENTO_PROGRESSO_LIMPEZA, (e) => aoReceber(e.payload));
}

/**
 * A única porta da tela para o motor. A tela só conhece este tipo.
 * Há duas versões: `motorReal` (abaixo) e `motorExemplo` (src/motorExemplo.ts).
 * Trocar uma pela outra é uma linha em `src/main.tsx`.
 */
export interface Motor {
  /** `true` quando os dados são inventados. A tela avisa isso em texto. */
  readonly ehExemplo: boolean;
  iniciarAnalise(): Promise<RespostaIniciarAnalise>;
  resultadoAnalise(analiseId: IdOperacao): Promise<Analise>;
  verificarItem(analiseId: IdOperacao, codigo: CodigoItem): Promise<Item>;
  previaLimpeza(pedido: PedidoPrevia): Promise<PreviaLimpeza>;
  limpar(pedido: PedidoLimpeza): Promise<RespostaLimpar>;
  resultadoLimpeza(limpezaId: IdOperacao): Promise<ResultadoLimpeza>;
  cancelar(operacaoId: IdOperacao): Promise<RespostaCancelar>;
  operacaoAtual(): Promise<OperacaoAtual | null>;
  historico(pedido: PedidoHistorico): Promise<PaginaHistorico>;
  avisoSemanal(config: ConfigAvisoSemanal): Promise<EstadoAvisoSemanal>;
  lerAvisoSemanal(): Promise<EstadoAvisoSemanal>;
  abertoPeloAviso(): Promise<boolean>;
  executarAcaoItem(pedido: PedidoAcaoItem): Promise<void>;
  religarHibernacao(): Promise<void>;
  ouvirProgressoAnalise(aoReceber: (p: ProgressoAnalise) => void): Promise<() => void>;
  ouvirProgressoLimpeza(aoReceber: (p: ProgressoLimpeza) => void): Promise<() => void>;
  ouvirAbertoPeloAviso(aoReceber: () => void): Promise<() => void>;
  procurarAtualizacao(automatica: boolean): Promise<EstadoAtualizacao>;
  /** `versao`: a que a pessoa viu. Se já for outra, recusa sem baixar. */
  instalarAtualizacao(versao: string): Promise<void>;
  ouvirProgressoAtualizacao(aoReceber: (p: ProgressoAtualizacao) => void): Promise<() => void>;
}

export const motorReal: Motor = {
  ehExemplo: false,
  iniciarAnalise,
  resultadoAnalise,
  verificarItem,
  previaLimpeza,
  limpar,
  resultadoLimpeza,
  cancelar,
  operacaoAtual,
  historico,
  avisoSemanal,
  lerAvisoSemanal,
  abertoPeloAviso,
  executarAcaoItem,
  religarHibernacao,
  ouvirProgressoAnalise,
  ouvirProgressoLimpeza,
  ouvirAbertoPeloAviso,
  procurarAtualizacao,
  instalarAtualizacao,
  ouvirProgressoAtualizacao,
};
