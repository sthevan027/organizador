// Pedidos de página do histórico. No contrato, a primeira página é a 1 (0 é recusada).
import type { Motor } from "./comandos";
import { ehPaginaHistorico, type ErroContrato, type PaginaHistorico, type ResumoLimpeza } from "./contrato";

export async function paginaDoHistorico(motor: Motor, pagina: number, porPagina: number | null = null): Promise<PaginaHistorico> {
  const pg = await motor.historico({ pagina, por_pagina: porPagina });
  if (!ehPaginaHistorico(pg)) throw { codigo: "interno", item: null } satisfies ErroContrato;
  return pg;
}

export async function ultimaLimpeza(motor: Motor): Promise<ResumoLimpeza | null> {
  return (await paginaDoHistorico(motor, 1, 1)).limpezas[0] ?? null;
}

export const temMaisPaginas = (pagina: number, totalPaginas: number) => pagina < totalPaginas;
