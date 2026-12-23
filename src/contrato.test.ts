import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  VALIDADE_ANALISE_MINUTOS,
  analiseExpirou,
  codigoItemValido,
  codigosMarcadosDeInicio,
  ehAnalise,
  ehErroContrato,
  ehEstadoAvisoSemanal,
  ehItem,
  ehOperacaoAtual,
  ehPaginaHistorico,
  ehPedidoLimpeza,
  ehPreviaLimpeza,
  ehProgressoAnalise,
  ehProgressoLimpeza,
  ehResultadoLimpeza,
  itemPodeSerMarcado,
  subItemPodeSerMarcado,
  totalSelecionado,
  type Analise,
} from "./contrato";

const exemplo = (nome: string): unknown =>
  JSON.parse(readFileSync(new URL(`../contrato/exemplos/${nome}.json`, import.meta.url), "utf8"));

/** O exemplo compartilhado com o motor ganha `previa_id` junto com o lado Rust; o que vier no arquivo vale. */
const comPreviaId = (nome: string): object => ({ previa_id: "previa-de-teste", ...(exemplo(nome) as object) });

describe("exemplos compartilhados com o Rust", () => {
  it("analise", () => expect(ehAnalise(exemplo("analise"))).toBe(true));
  it("progresso da análise", () =>
    expect(ehProgressoAnalise(exemplo("progresso_analise"))).toBe(true));
  it("progresso da limpeza", () =>
    expect(ehProgressoLimpeza(exemplo("progresso_limpeza"))).toBe(true));
  it("operação atual", () => expect(ehOperacaoAtual(exemplo("operacao_atual"))).toBe(true));
  it("prévia da limpeza", () => expect(ehPreviaLimpeza(comPreviaId("previa_limpeza"))).toBe(true));
  it("pedido de limpeza", () => expect(ehPedidoLimpeza(comPreviaId("pedido_limpeza"))).toBe(true));
  it("resultado de limpeza", () =>
    expect(ehResultadoLimpeza(exemplo("resultado_limpeza"))).toBe(true));
  it("pagina de historico", () =>
    expect(ehPaginaHistorico(exemplo("pagina_historico"))).toBe(true));
  it("aviso semanal", () =>
    expect(ehEstadoAvisoSemanal(exemplo("estado_aviso_semanal"))).toBe(true));
  it("erro", () => expect(ehErroContrato(exemplo("erro"))).toBe(true));

  it("só caminho_exibicao tem caminho de arquivo", () => {
    for (const nome of [
      "analise",
      "progresso_analise",
      "progresso_limpeza",
      "operacao_atual",
      "pedido_limpeza",
      "previa_limpeza",
      "resultado_limpeza",
      "pagina_historico",
      "estado_aviso_semanal",
      "erro",
    ]) {
      const texto = JSON.stringify(exemplo(nome), (k, v) => (k === "caminho_exibicao" ? null : v));
      expect(texto, nome).not.toMatch(/[A-Za-z]:\\/);
      expect(texto, nome).not.toContain("Users");
    }
  });
  it("o pedido nunca tem campo de caminho", () => {
    expect(Object.keys(comPreviaId("pedido_limpeza")).sort()).toEqual([
      "analise_id",
      "codigos",
      "confirmacao",
    "previa_id",
    ]);
  });
});

describe("guardas recusam dados fora do contrato", () => {
  const analise = exemplo("analise") as Analise;

  it("item fora do grupo seguro não pode vir marcado", () => {
    const ruim = { ...analise.itens[1], vem_marcado: true };
    expect(ehItem(ruim)).toBe(false);
  });
  it("codigo de item com caminho é recusado", () => {
    expect(ehItem({ ...analise.itens[0], codigo: "C:\\Windows" })).toBe(false);
    expect(codigoItemValido("../x")).toBe(false);
    expect(codigoItemValido("cache_npm")).toBe(true);
  });
  it("validade diferente de 30 minutos é recusada", () => {
    expect(ehAnalise({ ...analise, valida_ate: "2026-12-21T13:00:00Z" })).toBe(false);
  });
  it("itens_total pode ser nulo, mas não negativo", () => {
    const p = exemplo("progresso_analise") as object;
    expect(ehProgressoAnalise({ ...p, itens_total: null })).toBe(true);
    expect(ehProgressoAnalise({ ...p, itens_total: -1 })).toBe(false);
  });
  it("item bloqueado sem bloqueio, ou só para saber com destino, é recusado", () => {
    expect(ehItem({ ...analise.itens[0], estado: "bloqueado" })).toBe(false);
    expect(ehItem({ ...analise.itens[4], destino: "lixeira" })).toBe(false);
  });
  it("soma dos sub-itens diferente do item é recusada", () => {
    expect(ehItem({ ...analise.itens[1], tamanho_bytes: 1 })).toBe(false);
  });
  it("código repetido entre item e sub-item é recusado", () => {
    const item = analise.itens[1];
    const repetido = {
      ...analise,
      itens: [analise.itens[0], { ...item, sub_itens: [{ ...item.sub_itens[0], codigo: "temporarios_usuario" }, item.sub_itens[1]] }],
    };
    expect(ehAnalise(repetido)).toBe(false);
  });
  it("lixeira não pode liberar espaço no resultado", () => {
    const r = exemplo("resultado_limpeza") as { apagados: { bytes_liberados: number }[] };
    const ruim = { ...r, apagados: [r.apagados[0], { ...r.apagados[1], bytes_liberados: 5 }] };
    expect(ehResultadoLimpeza(ruim)).toBe(false);
  });
  it("item limpo em parte está em apagados e em pulados, e a soma fecha", () => {
    const r = exemplo("resultado_limpeza") as {
      apagados: { codigo: string; arquivos_apagados: number }[];
      pulados: { codigo: string; arquivos_pulados: number; motivo: string }[];
    };
    const apagado = r.apagados.find((a) => a.codigo === "temporarios_usuario");
    const pulado = r.pulados.find((p) => p.codigo === "temporarios_usuario");
    expect(apagado && pulado).toBeTruthy();
    expect(pulado?.motivo).toBe("em_uso");
    expect((apagado?.arquivos_apagados ?? 0) + (pulado?.arquivos_pulados ?? 0)).toBe(
      analise.itens[0].quantidade_arquivos,
    );
    expect(ehResultadoLimpeza(r)).toBe(true);
  });
  it("bytes_nao_apagados do resultado é a soma de pulados e erros", () => {
    const r = exemplo("resultado_limpeza") as { bytes_nao_apagados: number };
    expect(ehResultadoLimpeza(r)).toBe(true);
    expect(ehResultadoLimpeza({ ...r, bytes_nao_apagados: r.bytes_nao_apagados + 1 })).toBe(false);
  });
  it("item que será pulado fica fora de bytes_total e entra em bytes_pulados", () => {
    const p = comPreviaId("previa_limpeza") as {
      bytes_total: number;
      bytes_definitivos: number;
      bytes_pulados: number;
      itens: { sera_pulado: string | null; tamanho_bytes: number }[];
    };
    const pulados = p.itens.filter((i) => i.sera_pulado !== null);
    expect(pulados.length).toBeGreaterThan(0);
    expect(p.bytes_pulados).toBe(pulados.reduce((s, i) => s + i.tamanho_bytes, 0));
    expect(ehPreviaLimpeza(p)).toBe(true);
    const somado = {
      ...p,
      bytes_total: p.bytes_total + p.bytes_pulados,
      bytes_definitivos: p.bytes_definitivos + p.bytes_pulados,
    };
    expect(ehPreviaLimpeza(somado)).toBe(false);
  });
  it("o pedido de limpeza leva só os códigos que a prévia não pula", () => {
    const p = comPreviaId("previa_limpeza") as {
      bytes_total: number;
      itens: { codigo: string; sera_pulado: string | null }[];
    };
    const pedido = comPreviaId("pedido_limpeza") as {
      codigos: string[];
      confirmacao: { bytes_exibidos: number };
    };
    expect(pedido.codigos).toEqual(p.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo));
    expect(pedido.confirmacao.bytes_exibidos).toBe(p.bytes_total);
  });
  it("prévia cuja soma não fecha é recusada", () => {
    const p = comPreviaId("previa_limpeza") as object;
    expect(ehPreviaLimpeza({ ...p, bytes_total: 1 })).toBe(false);
  });
  it("hora do aviso fora de 0 a 23 é recusada", () => {
    const e = exemplo("estado_aviso_semanal") as { config: object };
    expect(ehEstadoAvisoSemanal({ ...e, config: { ...e.config, hora: 24 } })).toBe(false);
  });
});

describe("ajudantes", () => {
  const analise = exemplo("analise") as Analise;

  it("a análise vale 30 minutos", () => {
    const criada = new Date(analise.criada_em).getTime();
    expect(analiseExpirou(analise, new Date(criada + (VALIDADE_ANALISE_MINUTOS * 60_000 - 1)))).toBe(
      false,
    );
    expect(analiseExpirou(analise, new Date(criada + VALIDADE_ANALISE_MINUTOS * 60_000))).toBe(true);
  });
  it("só itens sem bloqueio e que não são 'só para saber' podem ser marcados", () => {
    expect(analise.itens.map(itemPodeSerMarcado)).toEqual([true, true, false, true, false, false]);
  });
  it("só o grupo seguro e sem bloqueio vem marcado", () => {
    expect(codigosMarcadosDeInicio(analise)).toEqual(["temporarios_usuario"]);
  });
  it("sub-item bloqueado não pode ser marcado", () => {
    const sub = analise.itens[1].sub_itens[0];
    expect(subItemPodeSerMarcado(sub)).toBe(true);
    expect(subItemPodeSerMarcado({ ...sub, bloqueio: { codigo: "programa_em_uso" } })).toBe(false);
  });
  it("o total soma sub-itens e ignora o código do item que tem sub-itens", () => {
    expect(totalSelecionado(analise, ["downloads_antigos_02"])).toBe(1_200_000_000);
    expect(totalSelecionado(analise, ["downloads_antigos"])).toBe(0);
  });
  it("o total conta cada item uma vez", () => {
    expect(totalSelecionado(analise, ["temporarios_usuario", "temporarios_usuario"])).toBe(
      1_500_000_000,
    );
  });
});
