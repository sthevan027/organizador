// Regras de marcação. Só o que pode ser marcado entra: bloqueado e "só para saber" nunca.
import {
  itemPodeSerMarcado,
  subItemPodeSerMarcado,
  type Analise,
  type CodigoItem,
  type Item,
  type SubItem,
} from "./contrato";

export type Marcados = ReadonlySet<CodigoItem>;

function acharUnidade(
  analise: Analise,
  codigo: CodigoItem,
): { item: Item; sub: SubItem | null } | null {
  for (const item of analise.itens) {
    if (item.codigo === codigo) return { item, sub: null };
    const sub = item.sub_itens.find((s) => s.codigo === codigo);
    if (sub) return { item, sub };
  }
  return null;
}

/** Só unidades de limpeza: item sem sub-itens, ou um sub-item livre. */
export function podeMarcar(analise: Analise, codigo: CodigoItem): boolean {
  const achado = acharUnidade(analise, codigo);
  if (achado === null) return false;
  const { item, sub } = achado;
  if (item.grupo === "so_para_saber" || item.bloqueio !== null) return false;
  if (sub !== null) return subItemPodeSerMarcado(sub);
  return item.sub_itens.length === 0 && itemPodeSerMarcado(item);
}

export function alternar(analise: Analise, marcados: Marcados, codigo: CodigoItem): Set<CodigoItem> {
  const novo = new Set(marcados);
  if (novo.has(codigo)) {
    novo.delete(codigo);
  } else if (podeMarcar(analise, codigo)) {
    novo.add(codigo);
  }
  return novo;
}

/** Unidades marcáveis de um item: ele mesmo ou os sub-itens livres. */
export function unidadesMarcaveis(analise: Analise, item: Item): CodigoItem[] {
  const codigos = item.sub_itens.length === 0 ? [item.codigo] : item.sub_itens.map((s) => s.codigo);
  return codigos.filter((c) => podeMarcar(analise, c));
}

/** Ctrl+A: marca só o grupo Seguro. Os outros grupos não têm "marcar tudo". */
export function marcarGrupoSeguro(analise: Analise, marcados: Marcados): Set<CodigoItem> {
  const novo = new Set(marcados);
  for (const item of analise.itens) {
    if (item.grupo !== "seguro") continue;
    for (const c of unidadesMarcaveis(analise, item)) novo.add(c);
  }
  return novo;
}

/** Tira das marcas o que deixou de poder ser marcado (ex.: ficou bloqueado). */
export function removerInvalidas(analise: Analise, marcados: Marcados): Set<CodigoItem> {
  return new Set([...marcados].filter((c) => podeMarcar(analise, c)));
}

export function marcadosDoItem(analise: Analise, item: Item, marcados: Marcados): number {
  return unidadesMarcaveis(analise, item).filter((c) => marcados.has(c)).length;
}

/** Quanto cabe nos grupos que dá para limpar. */
export function totalLimpavel(analise: Analise): number {
  return analise.itens.filter((i) => i.grupo !== "so_para_saber").reduce((s, i) => s + i.tamanho_bytes, 0);
}

/** Item que só avisa que os restos não foram procurados (pastas de programas não conferidas): sem tamanho, fora das contagens. */
export function soAviso(item: Item): boolean {
  return item.codigo === "restos_programas" && item.grupo === "so_para_saber";
}

export function itensDoGrupo(analise: Analise, grupo: Item["grupo"]): Item[] {
  return analise.itens.filter((i) => i.grupo === grupo);
}

export function substituirItem(analise: Analise, novo: Item): Analise {
  return { ...analise, itens: analise.itens.map((i) => (i.codigo === novo.codigo ? novo : i)) };
}

/** Nome de qualquer unidade (item ou sub-item) a partir do código. */
export function nomeDaUnidade(analise: Analise | null, codigo: CodigoItem | null): string | null {
  if (analise === null || codigo === null) return null;
  const achado = acharUnidade(analise, codigo);
  if (achado === null) return null;
  return achado.sub?.nome ?? achado.item.nome;
}

export interface TotaisMarcados {
  quantidade: number;
  /** Libera espaço de verdade (apagado de vez). */
  definitivo: number;
  /** Vai para a Lixeira. Nunca soma com `definitivo`. */
  lixeira: number;
  algumEstimado: boolean;
}

export function totaisMarcados(analise: Analise, marcados: Marcados): TotaisMarcados {
  const t: TotaisMarcados = { quantidade: 0, definitivo: 0, lixeira: 0, algumEstimado: false };
  for (const codigo of marcados) {
    const achado = acharUnidade(analise, codigo);
    if (achado === null || !podeMarcar(analise, codigo)) continue;
    const bytes = achado.sub?.tamanho_bytes ?? achado.item.tamanho_bytes;
    const estimado = achado.sub?.tamanho_estimado ?? achado.item.tamanho_estimado;
    t.quantidade += 1;
    if (achado.item.destino === "lixeira") t.lixeira += bytes;
    else t.definitivo += bytes;
    if (estimado) t.algumEstimado = true;
  }
  return t;
}

/** Próximo índice para Seta para cima/baixo, Home e End numa lista de `total` controles. */
export function proximoIndice(total: number, atual: number, tecla: string): number {
  if (total <= 0) return -1;
  if (tecla === "ArrowDown") return atual < 0 ? 0 : Math.min(total - 1, atual + 1);
  if (tecla === "ArrowUp") return atual < 0 ? 0 : Math.max(0, atual - 1);
  if (tecla === "Home") return 0;
  if (tecla === "End") return total - 1;
  return atual;
}
