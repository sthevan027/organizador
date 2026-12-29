import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { Analise, PreviaLimpeza, ResultadoLimpeza } from "./contrato";
import { criarMotorExemplo, type Cenario } from "./motorExemplo";
import { marcarGrupoSeguro } from "./selecao";
import { Analisando, AnaliseVazia, ErroTela } from "./telas/Analisando";
import { Confirmacao } from "./telas/Confirmacao";
import { Lista } from "./telas/Lista";
import { Historico } from "./telas/Historico";
import { ReligarHibernacao, religarAoEntrarNaTela } from "./telas/Hibernacao";
import { AvisoSemanal } from "./telas/Aviso";
import { AVISO_POR_CODIGO } from "./textos";
import { Limpando, ResultadoTela } from "./telas/Limpeza";
import { formatarBytes } from "./formato";

const nada = () => {};

// O motor de exemplo anda por temporizadores. Com o relógio falso, o teste não
// depende da velocidade da máquina (no Windows, cada espera real custa ~15 ms).
async function semEsperar<T>(iniciar: () => Promise<T>): Promise<T> {
  vi.useFakeTimers({ toFake: ["setTimeout"] });
  try {
    const iniciado = await iniciar();
    await vi.runAllTimersAsync();
    return iniciado;
  } finally {
    vi.useRealTimers();
  }
}

async function analisar(cenario: Cenario = "normal") {
  const motor = criarMotorExemplo({ passoMs: 0, cenario });
  const { analise_id } = await semEsperar(() => motor.iniciarAnalise());
  return { motor, analise: await motor.resultadoAnalise(analise_id) };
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

describe("leitor de tela na lista", () => {
  it("descreve a caixa com o destino, o estimado e a permissão do Windows", async () => {
    const { analise } = await analisar();
    const itens = analise.itens.map((i) => ({ ...i, tamanho_estimado: true, precisa_admin: true }));
    const html = lista({ ...analise, itens });
    const [, codigo, ids] = html.match(/id="marca-([\w-]+)"[^>]*?aria-describedby="([^"]+)"/)!;
    expect(ids.split(" ")).toEqual([`desc-${codigo}`, `est-${codigo}`, `adm-${codigo}`]);
    for (const id of ids.split(" ")) expect(html).toContain(`id="${id}"`);
  });
});

describe("tela de resultado da análise", () => {
  it("mostra os três grupos e deixa marcado só o Seguro", async () => {
    const { analise } = await analisar();
    // A tela mostra um grupo por vez: cada um é conferido aberto.
    const grupos = (["seguro", "voce_decide", "so_para_saber"] as const).map((g) => lista(analise, { grupoInicial: g }));
    expect(grupos[0]).toContain("grupo-seguro");
    expect(grupos[1]).toContain("grupo-voce_decide");
    expect(grupos[2]).toContain("grupo-so_para_saber");
    const bloqueado = grupos[1]!.match(/<li class="item bloqueado"[\s\S]*?<\/li>/)![0];
    expect(bloqueado).toMatch(/<input[^>]*disabled/);
    expect(bloqueado).not.toMatch(/checked/);
    for (const html of grupos) {
      expect(html).not.toMatch(PROIBIDO);
      expect(html).not.toMatch(/\b0 arquivos/);
    }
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
  const { limpeza_id } = await semEsperar(() => motor.limpar({
    analise_id: analise.analise_id,
    previa_id: previa.previa_id,
    codigos: marcados,
    confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total },
  }));
  return { previa, resultado: await motor.resultadoLimpeza(limpeza_id), analise };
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
      <Historico limpezas={[l(2), l(0)]} temMais={false} carregandoMais={false} erro={null} onCarregarMais={nada} onVoltar={nada} />,
    );
    expect(html.match(/sem passar pela Lixeira/g)?.length).toBe(1);
    expect(html).toContain("2 itens foram apagados");
  });
});

describe("tarefa 8: hibernação e passos com administrador", () => {
  const html = (e: Parameters<typeof ReligarHibernacao>[0]["estado"]) =>
    renderToStaticMarkup(<ReligarHibernacao estado={e} onReligar={nada} />);

  it("avisa antes que o Windows vai pedir permissão", () => {
    const h = html({ t: "parado" });
    expect(h).toContain("O Windows vai pedir sua permissão");
    expect(h).toContain("Religar hibernação");
    expect(h).not.toContain("disabled");
  });

  it("mostra a espera e trava o botão", () => {
    const h = html({ t: "esperando" });
    expect(h).toContain("Esperando a permissão do Windows…");
    expect(h).toContain("disabled");
  });

  it("sucesso, permissão negada e operação em andamento", () => {
    expect(html({ t: "ok" })).toContain("Hibernação ligada de novo.");
    const negado = html({ t: "erro", codigo: "admin_negado" });
    expect(negado).toContain("Você não deu permissão ao Windows.");
    expect(negado).toContain("Nada mudou.");
    expect(html({ t: "erro", codigo: "ja_existe_operacao_em_andamento" })).toContain(
      "Já tem uma análise ou limpeza em andamento.",
    );
  });

  it("resultado só oferece religar se a hibernação foi apagada; Ajustes sempre", async () => {
    const { resultado } = await limpar("normal");
    const religar = { estado: { t: "parado" } as const, onReligar: nada };
    const sem = renderToStaticMarkup(<ResultadoTela resultado={resultado} onAnalisarDeNovo={nada} onHistorico={nada} religar={religar} />);
    expect(sem).not.toContain("Religar hibernação");
    const base = resultado.apagados[0];
    const r: ResultadoLimpeza = { ...resultado, apagados: [{ ...base, codigo: "hibernacao", nome: "Hibernação" }] };
    const com = renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} religar={religar} />);
    expect(com).toContain("Religar hibernação");
    const ajustes = renderToStaticMarkup(
      <AvisoSemanal estado={null} erro={null} salvando={false} onSalvar={nada} onVoltar={nada} religar={religar} />,
    );
    expect(ajustes).toContain("Religar hibernação");
  });

  it("o resultado de um religar antigo some ao começar nova limpeza ou abrir Ajustes", () => {
    expect(religarAoEntrarNaTela({ t: "ok" }, "limpando")).toEqual({ t: "parado" });
    expect(religarAoEntrarNaTela({ t: "ok" }, "aviso")).toEqual({ t: "parado" });
    expect(religarAoEntrarNaTela({ t: "erro", codigo: "admin_negado" }, "aviso")).toEqual({ t: "parado" });
    // Esperando a permissão: não zera. Outras telas: não mexem.
    expect(religarAoEntrarNaTela({ t: "esperando" }, "aviso")).toEqual({ t: "esperando" });
    expect(religarAoEntrarNaTela({ t: "ok" }, "resultado")).toEqual({ t: "ok" });
  });

  it("textos de hibernação e componentes do Windows", () => {
    expect(AVISO_POR_CODIGO.hibernacao).toContain("desliga a hibernação e a inicialização rápida");
    expect(AVISO_POR_CODIGO.hibernacao).toContain("botão Religar hibernação");
    expect(AVISO_POR_CODIGO.hibernacao).not.toContain("configurações do Windows");
    expect(AVISO_POR_CODIGO.componentes_windows).toContain("Pode demorar bastante e não tem volta.");
  });

  it("cancelar durante passo com administrador diz que vale para depois do passo", () => {
    const prog = (item: string) => ({
      operacao_id: "l1", estado: "em_andamento" as const, item_atual: item, itens_concluidos: 0, itens_total: 2,
      bytes_liberados: 0, bytes_enviados_lixeira: 0, erro: null,
    });
    const props = { nomeAtual: "x", confirmandoCancelar: false, onCancelar: nada, onConfirmarCancelar: nada, onDesistirCancelar: nada };
    for (const c of ["componentes_windows", "temporarios_windows"]) {
      expect(renderToStaticMarkup(<Limpando {...props} progresso={prog(c)} />)).toContain("Cancelar depois deste passo");
    }
    const admin = renderToStaticMarkup(<Limpando {...props} progresso={prog("hibernacao")} />);
    expect(admin).toContain("não para no meio");
    expect(admin).toContain("Cancelar depois deste passo");
    const comum = renderToStaticMarkup(<Limpando {...props} progresso={prog("temporarios_usuario")} />);
    expect(comum).not.toContain("não para no meio");
    expect(comum).toContain("Cancelar limpeza");
  });
});

describe("resultado com item sem confirmação", () => {
  const religar = { estado: { t: "parado" } as const, onReligar: nada };
  const tela = (r: Parameters<typeof ResultadoTela>[0]["resultado"]) =>
    renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} religar={religar} />);

  it("o título não diz concluída, os totais saem separados e dá para religar", async () => {
    const { resultado } = await limpar("resultado_incerto", ["temporarios_usuario", "hibernacao"]);
    const html = tela(resultado);
    expect(html).toContain("Limpeza terminou sem confirmar tudo");
    expect(html).not.toContain("Limpeza concluída");
    expect(html).toContain(`Ficou sem apagar: ${formatarBytes(20_000_000)}.`);
    expect(html).toContain(`<strong>Sem confirmação: ${formatarBytes(6_400_000_000)}</strong>`);
    expect(html).toContain("Não sabemos se foi apagado.");
    expect(html.indexOf("Liberado de verdade")).toBeLessThan(html.indexOf("Sem confirmação:"));
    expect(html.indexOf("Sem confirmação:")).toBeLessThan(html.indexOf("Enviado para a Lixeira"));
    expect(html).toContain("Sem confirmação (1)");
    expect(html.indexOf("Sem confirmação (1)")).toBeLessThan(html.indexOf("Pulados (") >>> 0);
    expect(html).not.toContain('class="boneco');
    expect(html).not.toContain('class="fita');
    expect(html).toContain("Não deu para confirmar se a hibernação foi desligada.");
    expect(html).toContain("Religar hibernação");
    expect(html).not.toContain("ficaram desligadas");
  });

  it("limpeza parada com item sem confirmação e 0 bytes: lista o item, sem bloco de total nem Pulados", async () => {
    const { resultado } = await limpar("resultado_incerto", ["temporarios_usuario", "hibernacao"]);
    const pulados = resultado.pulados
      .filter((x) => x.motivo === "resultado_incerto")
      .map((x) => ({ ...x, bytes_nao_apagados: 0 }));
    const html = tela({ ...resultado, estado: "cancelada", pulados, bytes_nao_apagados: 0 });
    expect(html).toContain("Limpeza parada");
    expect(html).toContain("Sem confirmação (1)");
    expect(html).toContain(pulados[0]!.nome);
    expect(html).not.toContain("Sem confirmação:");
    expect(html).not.toContain("Pulados");
    expect(html).not.toContain('class="boneco');
    expect(html).not.toContain('class="fita');
  });

  it("sem dúvida nenhuma, segue concluída e sem a segunda linha", async () => {
    const { resultado } = await limpar("normal", ["temporarios_usuario"]);
    const html = tela(resultado);
    expect(html).toContain("Limpeza concluída");
    expect(html).not.toContain("Sem confirmação");
    expect(html).toContain('class="boneco');
    expect(html).toContain('class="fita');
    expect(html).not.toContain("Religar hibernação");
  });
});
