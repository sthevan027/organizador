import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { EstadoAvisoSemanal } from "./contrato";
import { minutosRestantes } from "./formato";
import { nomeDaEtapa } from "./textos";
import { AvisoSemanal } from "./telas/Aviso";
import { textoAviso } from "./telas/Inicio";
import { Limpando } from "./telas/Limpeza";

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

  it("aviso: formulário travado enquanto lê, sem mostrar valores de mentira", () => {
    const html = renderToStaticMarkup(
      <AvisoSemanal estado={null} erro={null} salvando={false} onSalvar={nada} onVoltar={nada} />,
    );
    expect(html).toMatch(/<fieldset[^>]*disabled/);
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
