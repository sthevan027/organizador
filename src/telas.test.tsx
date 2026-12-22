import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Analise, PreviaLimpeza, ResultadoLimpeza } from "./contrato";
import { criarMotorExemplo, type Cenario } from "./motorExemplo";
import { marcarGrupoSeguro } from "./selecao";
import { Analisando, AnaliseVazia, ErroTela } from "./telas/Analisando";
import { Confirmacao } from "./telas/Confirmacao";
import { Lista } from "./telas/Lista";
import { Historico } from "./telas/Historico";
import { Limpando, ResultadoTela } from "./telas/Limpeza";

const nada = () => {};
const esperar = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function analisar(cenario: Cenario = "normal") {
  const motor = criarMotorExemplo({ passoMs: 0, cenario });
  const { analise_id } = await motor.iniciarAnalise();
  for (let i = 0; i < 300; i++) {
    try {
      return { motor, analise: await motor.resultadoAnalise(analise_id) };
    } catch {
      await esperar(1);
    }
  }
  throw new Error("sem análise");
}

function lista(analise: Analise, extra: Partial<Parameters<typeof Lista>[0]> = {}) {
  return renderToStaticMarkup(
    <Lista
      analise={analise}
      marcados={marcarGrupoSeguro(analise, new Set())}
      agora={new Date(analise.criada_em)}
      verificando={new Set()}
      erro={null}
      abertosInicial={["pastas_compilacao"]}
      onAlternar={nada}
      onMarcarSeguro={nada}
      onVerificar={nada}
      onAbrirDesinstalar={nada}
      onLimpar={nada}
      onAnalisarDeNovo={nada}
      {...extra}
    />,
  );
}

const PROIBIDO = /não é usado|nao e usado|não usa mais|nunca usou/i;

describe("tela de resultado da análise", () => {
  it("mostra os três grupos e deixa marcado só o Seguro", async () => {
    const { analise } = await analisar();
    const html = lista(analise);
    expect(html).toContain("grupo-seguro");
    expect(html).toContain("grupo-voce_decide");
    expect(html).toContain("grupo-so_para_saber");
    const bloqueado = html.match(/<li class="item bloqueado"[\s\S]*?<\/li>/)![0];
    expect(bloqueado).toMatch(/<input[^>]*disabled/);
    expect(bloqueado).not.toMatch(/checked/);
    expect(html).not.toMatch(PROIBIDO);
    expect(html).not.toMatch(/\b0 arquivos/);
  });

  it("mostra o que será liberado e o que vai para a Lixeira em separado", async () => {
    const { analise } = await analisar();
    const html = lista(analise);
    expect(html).toContain("de verdade");
    expect(html).toContain("Lixeira");
  });

  it("avisa quando a análise está velha e trava o botão", async () => {
    const { analise } = await analisar("analise_velha");
    const html = lista(analise, { agora: new Date() });
    expect(html).toMatch(/Analisar de novo/);
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Limpar selecionados/);
  });

  it("mostra erro em texto simples", async () => {
    const { analise } = await analisar();
    expect(lista(analise, { erro: "admin_negado" })).toContain("role=\"alert\"");
  });
});

describe("telas de andamento", () => {
  it("carregando, parando e cancelar", () => {
    const html = renderToStaticMarkup(<Analisando progresso={null} cancelando={false} onCancelar={nada} />);
    expect(html).toContain("Analisando o disco");
    expect(html).toContain("Cancelar");
    expect(renderToStaticMarkup(<Analisando progresso={null} cancelando={true} onCancelar={nada} />)).toContain("Parando");
  });

  it("vazio e erro", () => {
    expect(renderToStaticMarkup(<AnaliseVazia onAnalisar={nada} onInicio={nada} />)).toContain("Nada para limpar agora");
    const erro = renderToStaticMarkup(
      <ErroTela titulo="Não deu" codigo="sem_permissao" rotuloAcao="Tentar de novo" onAcao={nada} onInicio={nada} />,
    );
    expect(erro).toContain("Tentar de novo");
    expect(erro).toContain("role=\"alert\"");
  });

  it("limpeza em andamento mostra liberado e Lixeira separados", () => {
    const html = renderToStaticMarkup(
      <Limpando
        progresso={null}
        nomeAtual={null}
        confirmandoCancelar={true}
        onCancelar={nada}
        onConfirmarCancelar={nada}
        onDesistirCancelar={nada}
      />,
    );
    expect(html).toContain("Liberado até agora");
    expect(html).toContain("Enviado para a Lixeira até agora");
    expect(html).toContain("Sim, parar a limpeza");
  });
});

async function limpar(cenario: Cenario, codigos?: string[]) {
  const { motor, analise } = await analisar(cenario);
  const marcados = codigos ?? [...marcarGrupoSeguro(analise, new Set())];
  const previa = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: marcados });
  const { limpeza_id } = await motor.limpar({
    analise_id: analise.analise_id,
    codigos: marcados,
    confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total },
  });
  for (let i = 0; i < 300; i++) {
    try {
      return { previa, resultado: await motor.resultadoLimpeza(limpeza_id), analise };
    } catch {
      await esperar(1);
    }
  }
  throw new Error("sem resultado");
}

describe("confirmação e resultado", () => {
  it("confirmação mostra totais separados, itens pulados fora do total e foco em Voltar", async () => {
    const { motor, analise } = await analisar();
    const todos = analise.itens.flatMap((i) => (i.sub_itens.length ? i.sub_itens.map((s) => s.codigo) : [i.codigo]));
    const previa: PreviaLimpeza = await motor.previaLimpeza({
      analise_id: analise.analise_id,
      codigos: todos.filter((c) => analise.itens.find((i) => i.codigo === c)?.estado !== "bloqueado" && !c.startsWith("programa_")),
    });
    const html = renderToStaticMarkup(
      <Confirmacao previa={previa} erro={null} enviando={false} onVoltar={nada} onConfirmar={nada} onAnalisarDeNovo={nada} />,
    );
    expect(html).toContain("Libera até");
    expect(html).toContain("Vai para a Lixeira");
    expect(html).toContain("Apagar o que marquei");
    expect(html).not.toMatch(PROIBIDO);
  });

  it("resultado normal separa liberado de verdade e Lixeira", async () => {
    const { resultado } = await limpar("normal");
    const html = renderToStaticMarkup(<ResultadoTela resultado={resultado} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(html).toContain("Liberado de verdade");
    expect(html).toContain("Enviado para a Lixeira");
    expect(html).toContain("Anunciado antes de começar");
  });

  it("mostra item limpo em parte", async () => {
    const { resultado } = await limpar("normal");
    const r: ResultadoLimpeza = resultado;
    expect(r.pulados.length).toBeGreaterThan(0);
    const html = renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(html).toContain("limpo em parte");
  });
});


describe("confirmação: prazo, uso único e códigos novos", () => {
  async function previaDeExemplo() {
    const { motor, analise } = await analisar();
    const marcados = [...marcarGrupoSeguro(analise, new Set())];
    const previa = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: marcados });
    return { previa, analise };
  }
  const confirmacao = (props: Partial<Parameters<typeof Confirmacao>[0]> & { previa: PreviaLimpeza | null }) =>
    renderToStaticMarkup(
      <Confirmacao erro={null} enviando={false} onVoltar={nada} onConfirmar={nada} onAnalisarDeNovo={nada} {...props} />,
    );

  it("diz que nada é apagado antes do clique, o prazo e que a análise serve para uma limpeza só", async () => {
    const { previa, analise } = await previaDeExemplo();
    const html = confirmacao({ previa, validaAte: analise.valida_ate, agora: new Date(analise.criada_em) });
    expect(html).toContain("Nada é apagado até você clicar");
    expect(html).toMatch(/vale por mais 30 minutos e serve para uma\s+limpeza só/);
    expect(html).toContain("Só uma limpeza roda de cada vez");
  });

  it("com a análise vencida troca o botão de apagar por Analisar de novo", async () => {
    const { previa, analise } = await previaDeExemplo();
    const depois = new Date(new Date(analise.valida_ate).getTime() + 1000);
    const html = confirmacao({ previa, validaAte: analise.valida_ate, agora: depois });
    expect(html).toContain("ficou velha");
    expect(html).toContain("Analisar de novo");
    expect(html).not.toMatch(/>Apagar o que marquei<\/button>/);
  });

  it.each(["analise_expirada", "analise_ja_usada"] as const)("%s não deixa apagar", async (erro) => {
    const { previa } = await previaDeExemplo();
    const html = confirmacao({ previa, erro });
    expect(html).toContain("Analisar de novo");
    expect(html).not.toMatch(/>Apagar o que marquei<\/button>/);
  });

  it("limpeza em andamento ao pedir o resultado mostra o texto combinado", () => {
    const html = renderToStaticMarkup(
      <ErroTela
        titulo="A limpeza ainda não terminou"
        codigo="limpeza_em_andamento"
        rotuloAcao="Tentar de novo"
        onAcao={nada}
        onInicio={nada}
      />,
    );
    expect(html).toContain("A limpeza ainda está em andamento. Espere terminar para ver o resultado.");
  });

  it("resultado mostra os motivos novos de pulo em português simples", async () => {
    const { resultado } = await limpar("normal");
    const pulo = (motivo: "ja_nao_existe" | "lixeira_recusou") => ({
      codigo: "teste_" + motivo,
      nome: "Item de teste",
      motivo,
      item_pai: null,
      arquivos_pulados: 1,
      bytes_nao_apagados: 0,
    });
    const r: ResultadoLimpeza = {
      ...resultado,
      pulados: [pulo("ja_nao_existe"), pulo("lixeira_recusou")],
    };
    const html = renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(html).toContain("Já não estava mais lá: nada a fazer.");
    expect(html).toContain("O Windows não aceitou mandar para a Lixeira. O item ficou onde estava.");
  });
});

describe("apagado sem Lixeira e item grande demais", () => {
  it("nao_cabe_na_lixeira aparece como pulo, com o texto combinado", async () => {
    const { resultado } = await limpar("normal");
    const r: ResultadoLimpeza = {
      ...resultado,
      pulados: [
        { codigo: "grande", nome: "Item grande", motivo: "nao_cabe_na_lixeira", item_pai: null, arquivos_pulados: 1, bytes_nao_apagados: 10 },
      ],
    };
    const html = renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(html).toContain("Grande demais para a Lixeira. Não apagamos para não perder o item. Ele ficou onde estava.");
  });

  it("apagado sem Lixeira vai para seção própria, com aviso, fora da lista de apagados", async () => {
    const { resultado } = await limpar("normal");
    const base = resultado.apagados[0];
    const r: ResultadoLimpeza = {
      ...resultado,
      apagados: [{ ...base, codigo: "sumiu", nome: "Item sumido", destino: "definitivo", sem_lixeira: true, bytes_enviados_lixeira: 0, bytes_liberados: 5 }],
    };
    const html = renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(html).toContain("Apagados sem passar pela Lixeira (1)");
    expect(html).toContain("O Windows apagou este item sem passar pela Lixeira. Não dá para recuperar pela Lixeira.");
    expect(html).toContain("caixa-atencao");
    expect(html).toContain("Apagados (0)");
    expect(html).toContain("Nada foi apagado.");
  });

  it("sem item sem Lixeira a seção não aparece", async () => {
    const { resultado } = await limpar("normal");
    const html = renderToStaticMarkup(<ResultadoTela resultado={resultado} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(html).not.toContain("sem passar pela Lixeira");
  });

  it("histórico mantém o aviso depois", () => {
    const l = (n: number) => ({
      limpeza_id: "id" + n, estado: "concluida" as const, iniciada_em: "2026-01-01T10:00:00Z", terminada_em: "2026-01-01T10:01:00Z",
      bytes_liberados: 1, bytes_enviados_lixeira: 0, itens_apagados: 1, itens_pulados: 0, itens_com_erro: 0, itens_sem_lixeira: n,
    });
    const html = renderToStaticMarkup(
      <Historico limpezas={[l(2), l(0)]} local="d" temMais={false} carregandoMais={false} erro={null} onCarregarMais={nada} onVoltar={nada} />,
    );
    expect(html.match(/sem passar pela Lixeira/g)?.length).toBe(1);
    expect(html).toContain("2 itens foram apagados");
  });
});
