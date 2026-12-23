import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { EstadoAvisoSemanal, ResultadoLimpeza, ResumoLimpeza } from "./contrato";
import { criarMotorExemplo } from "./motorExemplo";
import { Historico } from "./telas/Historico";
import { minutosRestantes } from "./formato";
import { nomeDaEtapa } from "./textos";
import { AvisoSemanal } from "./telas/Aviso";
import { textoAviso } from "./telas/Inicio";
import { Limpando, ResultadoTela } from "./telas/Limpeza";

const nada = () => {};

function estado(dia: EstadoAvisoSemanal["config"]["dia"], minuto = 0): EstadoAvisoSemanal {
  return {
    config: { ligado: true, dia, hora: 9, minuto },
    agendamento_ativo: true,
    proxima_execucao: null,
    ultimo_resultado: null,
  };
}

describe("ajustes da revisão", () => {
  it("a validade nunca passa de 30 minutos", () => {
    const agora = new Date("2026-01-01T10:00:00Z");
    expect(minutosRestantes("2026-01-01T10:31:00Z", agora)).toBe(30);
    expect(minutosRestantes("2026-01-01T10:10:00Z", agora)).toBe(10);
    expect(minutosRestantes("2026-01-01T09:00:00Z", agora)).toBe(0);
  });

  it("etapa componentes_windows tem nome em português", () => {
    expect(nomeDaEtapa("componentes_windows")).toBe("componentes do Windows");
  });

  it("aviso: 'todo sábado/domingo' e 'toda segunda'", () => {
    expect(textoAviso(estado("sabado"))).toContain("todo sábado");
    expect(textoAviso(estado("domingo"))).toContain("todo domingo");
    expect(textoAviso(estado("segunda"))).toContain("toda segunda");
  });

  it("aviso: sem os campos enquanto lê, para não mostrar valores de mentira", () => {
    const html = renderToStaticMarkup(
      <AvisoSemanal estado={null} erro={null} salvando={false} onSalvar={nada} onVoltar={nada} />,
    );
    expect(html).not.toContain("<select");
    expect(html).not.toContain("switch");
    expect(html).not.toContain("Salvar");
    expect(html).toContain("Voltar ao início");
  });

  it("aviso: se a leitura falhou, oferece tentar de novo", () => {
    const html = renderToStaticMarkup(
      <AvisoSemanal estado={null} erro="historico_indisponivel" salvando={false} onSalvar={nada} onTentarDeNovo={nada} onVoltar={nada} />,
    );
    expect(html).toContain("Não deu para ler o aviso semanal");
    expect(html).toContain("Tentar de novo");
  });

  it("aviso: minuto fora de 0/15/30/45 aparece na lista", () => {
    const html = renderToStaticMarkup(
      <AvisoSemanal estado={estado("sabado", 10)} erro={null} salvando={false} onSalvar={nada} onVoltar={nada} />,
    );
    expect(html).toContain('value="10"');
  });

  it("limpeza: 'parando' aparece na hora quando a pessoa confirma", () => {
    const html = renderToStaticMarkup(
      <Limpando progresso={null} nomeAtual={null} confirmandoCancelar={false} cancelando onCancelar={nada} onConfirmarCancelar={nada} onDesistirCancelar={nada} />,
    );
    expect(html).toContain("Parando a limpeza");
  });
});

describe("plurais e itens que ficaram de fora", () => {
  const limpeza = (apagados: number, pulados: number, erros: number): ResumoLimpeza => ({
    limpeza_id: "x",
    iniciada_em: "2026-01-01T09:58:00-03:00",
    terminada_em: "2026-01-01T10:00:00-03:00",
    estado: "concluida",
    bytes_liberados: 0,
    bytes_enviados_lixeira: 0,
    itens_apagados: apagados,
    itens_pulados: pulados,
    itens_com_erro: erros,
    itens_sem_lixeira: 0,
  });

  it("histórico: singular quando é 1", () => {
    const html = renderToStaticMarkup(
      <Historico limpezas={[limpeza(1, 1, 1)]} local={null} temMais={false} carregandoMais={false} erro={null} onCarregarMais={nada} onVoltar={nada} />,
    );
    expect(html).toContain("1 apagado,");
    expect(html).toContain("1 pulado,");
    expect(html).not.toContain("1 pulados");
    expect(html).not.toContain("1 apagados");
  });

  it("histórico: plural quando não é 1", () => {
    const html = renderToStaticMarkup(
      <Historico limpezas={[limpeza(0, 2, 3)]} local={null} temMais={false} carregandoMais={false} erro={null} onCarregarMais={nada} onVoltar={nada} />,
    );
    expect(html).toContain("0 apagados,");
    expect(html).toContain("2 pulados,");
  });

  async function resultadoDeExemplo(): Promise<ResultadoLimpeza> {
    const motor = criarMotorExemplo({ passoMs: 0 });
    const { analise_id } = await motor.iniciarAnalise();
    let analise = null as Awaited<ReturnType<typeof motor.resultadoAnalise>> | null;
    for (let i = 0; i < 300 && !analise; i++) {
      try {
        analise = await motor.resultadoAnalise(analise_id);
      } catch {
        await new Promise((r) => setTimeout(r, 1));
      }
    }
    const codigos = analise!.itens.filter((i) => i.grupo === "seguro").map((i) => i.codigo);
    const previa = await motor.previaLimpeza({ analise_id, codigos });
    const { limpeza_id } = await motor.limpar({ analise_id, previa_id: previa.previa_id, codigos: previa.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo), confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total } });
    for (let i = 0; i < 300; i++) {
      try {
        return await motor.resultadoLimpeza(limpeza_id);
      } catch {
        await new Promise((r) => setTimeout(r, 1));
      }
    }
    throw new Error("sem resultado");
  }

  it("resultado: mostra 'Ficaram de fora' com nome e motivo, sem mexer nas somas", async () => {
    const r = await resultadoDeExemplo();
    const sem = renderToStaticMarkup(<ResultadoTela resultado={r} onAnalisarDeNovo={nada} onHistorico={nada} />);
    const com = renderToStaticMarkup(
      <ResultadoTela
        resultado={r}
        foraDaLimpeza={[{ codigo: "compilacao_projeto_b", nome: "Item de exemplo", motivo: "em_uso" }]}
        onAnalisarDeNovo={nada}
        onHistorico={nada}
      />,
    );
    expect(sem).not.toContain("Ficaram de fora");
    expect(com).toContain("Ficaram de fora (1)");
    expect(com).toContain("Item de exemplo");
    expect(com).toContain("Apagados (" + r.apagados.length + ")");
    expect(com).toContain("Liberado de verdade: " + sem.match(/Liberado de verdade: ([^<]*)</)![1]);
  });
});
