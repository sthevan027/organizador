// Visual B1: mapa, listas sem base, mascote e janela de permissão. Cliques e foco são conferidos no navegador.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { PreviaLimpeza, ProgressoAnalise } from "./contrato";
import { itensComAdmin, ItensComAdmin, umaVez } from "./JanelaPermissao";
import { blocos, Mapa, type Folha } from "./Mapa";
import { PARTES } from "./partes";
import { Analisando } from "./telas/Analisando";
import { Confirmacao } from "./telas/Confirmacao";
import { Limpando } from "./telas/Limpeza";

const nada = () => {};
const folha = (extra: Partial<Folha>): Folha => ({
  codigo: "cache_npm",
  nome: "Cache",
  bytes: 200 * 1048576,
  marcado: false,
  lixeira: false,
  ...extra,
});
const mapa = (f: Folha, saber = false) =>
  renderToStaticMarkup(<Mapa folhas={[f]} saber={saber} alvo={[]} onApontar={nada} onEscolher={nada} />).match(
    /<svg[\s\S]*<\/svg>/,
  )![0];

describe("mapa", () => {
  it("dá um bloco por 100 MB, e ao menos um ao item pequeno", () => {
    expect([blocos(0), blocos(1), blocos(1024 * 1048576)]).toEqual([0, 1, 10]);
  });

  it("separa marcado, sem marcar, Lixeira e só para saber", () => {
    expect(mapa(folha({}))).not.toContain('class="m"');
    expect(mapa(folha({ marcado: true }))).toContain('class="m"');
    // Um <g> só por item: outro por quadrado apagaria a cor do marcado.
    expect(mapa(folha({ marcado: true })).match(/<g\b/g)).toHaveLength(1);
    expect(mapa(folha({ marcado: true, lixeira: true }))).toContain('class="furo"');
    const saber = mapa(folha({ marcado: true, lixeira: true }), true);
    expect(saber).toContain('class="saber"');
    expect(saber).not.toContain("furo");
  });
});

const analisando = (extra: Partial<ProgressoAnalise>) =>
  renderToStaticMarkup(
    <Analisando
      progresso={{ itens_total: PARTES.length, itens_concluidos: 2, item_atual: PARTES[2], bytes_encontrados: 0, ...extra } as ProgressoAnalise}
      cancelando={false}
      onCancelar={nada}
    />,
  );

describe("lista de partes e de itens", () => {
  it("some quando não bate com o motor", () => {
    expect(analisando({})).toContain("Partes da análise");
    expect(analisando({ item_atual: "parte_nova" as ProgressoAnalise["item_atual"] })).not.toContain("Partes da análise");
    expect(analisando({ itens_total: 11 })).not.toContain("Partes da análise");
  });

  it("não aparece na limpeza sem a prévia", () => {
    const html = renderToStaticMarkup(
      <Limpando
        progresso={null}
        nomeAtual={null}
        confirmandoCancelar={false}
        onCancelar={nada}
        onConfirmarCancelar={nada}
        onDesistirCancelar={nada}
      />,
    );
    expect(html).not.toContain("Itens desta limpeza");
  });
});

const item = (codigo: string, sera_pulado: string | null = null) => ({ codigo, nome: codigo, tamanho_bytes: 1, sera_pulado });
const previa = {
  itens: [item("cache_npm"), item("hibernacao"), item("componentes_windows", "em_uso")],
  com_admin: ["hibernacao", "componentes_windows"],
} as unknown as PreviaLimpeza;

describe("janela de permissão", () => {
  it("lista só o que vai ser limpo e pede administrador", () => {
    expect(itensComAdmin(previa).map((i) => i.codigo)).toEqual(["hibernacao"]);
    const html = renderToStaticMarkup(<ItensComAdmin previa={previa} />);
    expect(html).toContain("Desliga a hibernação");
    expect(html).not.toContain("cache_npm");
    expect(itensComAdmin({ ...previa, com_admin: [] })).toEqual([]);
  });

  it("um segundo clique não repete a ação", () => {
    const acao = vi.fn();
    const continuar = umaVez(acao);
    continuar();
    continuar();
    expect(acao).toHaveBeenCalledTimes(1);
  });
});

describe("confirmação", () => {
  it("não tem mascote", () => {
    const html = renderToStaticMarkup(
      <Confirmacao previa={null} erro={null} enviando={false} onVoltar={nada} onConfirmar={nada} onAnalisarDeNovo={nada} />,
    );
    expect(html).not.toContain("boneco");
  });
});
