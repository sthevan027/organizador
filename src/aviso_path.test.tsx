// PATH ilegível: o item de restos vira só um aviso, sem tamanho nem contagem.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Analise } from "./contrato";
import { Controle } from "./controle";
import { criarMotorExemplo } from "./motorExemplo";
import { soAviso, totalLimpavel } from "./selecao";
import { AnaliseVazia } from "./telas/Analisando";
import { Lista } from "./telas/Lista";

const nada = () => {};
const TEXTO =
  "Não deu para ler a lista de pastas de programas do Windows (PATH). Por segurança, não procuramos restos de programas desta vez.";

async function analisar() {
  const motor = criarMotorExemplo({ passoMs: 0, cenario: "path_ilegivel" });
  const { analise_id } = await motor.iniciarAnalise();
  for (let i = 0; i < 300; i++) {
    try {
      return { motor, analise: await motor.resultadoAnalise(analise_id) };
    } catch {
      await new Promise((r) => setTimeout(r, 1));
    }
  }
  throw new Error("sem análise");
}

const lista = (analise: Analise) =>
  renderToStaticMarkup(
    <Lista
      analise={analise}
      marcados={new Set()}
      agora={new Date(analise.criada_em)}
      verificando={new Set()}
      erro={null}
      grupoInicial="so_para_saber"
      onAlternar={nada}
      onMarcarSeguro={nada}
      onVerificar={nada}
      onAbrirDesinstalar={nada}
      onLimpar={nada}
      onAnalisarDeNovo={nada}
    />,
  );

describe("aviso do PATH na lista", () => {
  it("mostra o texto sem tamanho e não muda total nem contagem do grupo", async () => {
    const { analise } = await analisar();
    const sem = { ...analise, itens: analise.itens.filter((i) => !soAviso(i)) };
    expect(sem.itens.length).toBe(analise.itens.length - 1);
    expect(totalLimpavel(analise)).toBe(totalLimpavel(sem));

    const html = lista(analise);
    const linha = html.match(/<li[^>]*data-item="restos_programas".*?<\/li>/)![0];
    expect(linha).toContain(TEXTO);
    expect(linha).not.toMatch(/0 MB|class="tamanho"|<button|<input/);
    const grupos = (h: string) => h.match(/<div class="b-grupos".*?<\/div>/)![0];
    expect(grupos(html)).toBe(grupos(lista(sem)));
  });

  it("sozinho no grupo, não mostra número nenhum nem mapa", async () => {
    const { analise } = await analisar();
    const itens = analise.itens.filter((i) => i.grupo !== "so_para_saber" || soAviso(i));
    const html = lista({ ...analise, itens });
    const botao = html.match(/<button[^>]*class="b-grupo" data-nav="true" aria-pressed="true".*?<\/button>/)![0];
    expect(botao).not.toMatch(/\d|class="num"|b-gcont/);
    expect(html).not.toContain('class="mapa"');
  });

  it("vem no topo do grupo, mesmo sendo o último na análise", async () => {
    const { analise } = await analisar();
    const aviso = analise.itens.find(soAviso)!;
    const outros = analise.itens.filter((i) => !soAviso(i));
    const linhas = (h: string) => [...h.matchAll(/<li[^>]*data-item="([^"]+)"/g)].map((m) => m[1]);
    const semAviso = linhas(lista({ ...analise, itens: outros }));
    expect(semAviso.length).toBeGreaterThan(1);

    expect(linhas(lista({ ...analise, itens: [...outros, aviso] }))).toEqual([aviso.codigo, ...semAviso]);
  });
});

describe("análise só com o aviso do PATH", () => {
  it("vai para a tela de nada para limpar, que mostra o aviso", async () => {
    const { motor, analise } = await analisar();
    const soEle = { ...analise, itens: analise.itens.filter(soAviso) };
    let aoProgresso: Parameters<typeof motor.ouvirProgressoAnalise>[0] = nada;
    const c = new Controle({
      ...motor,
      iniciarAnalise: async () => ({ analise_id: soEle.analise_id }),
      resultadoAnalise: async () => soEle,
      ouvirProgressoAnalise: async (cb) => {
        aoProgresso = cb;
        return nada;
      },
    });
    c.conectar();
    await c.analisar();
    aoProgresso({
      operacao_id: soEle.analise_id,
      estado: "concluida",
      item_atual: null,
      itens_concluidos: 1,
      itens_total: 1,
      bytes_encontrados: 0,
      erro: null,
    });
    await new Promise((r) => setTimeout(r, 0));
    expect(c.lerEstado().tela.t).toBe("vazio");

    const html = renderToStaticMarkup(<AnaliseVazia aviso={TEXTO} onAnalisar={nada} onInicio={nada} />);
    expect(html).toContain(TEXTO);
    expect(html).not.toContain("em ordem");
  });
});
