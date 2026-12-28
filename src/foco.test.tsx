// Foco do teclado e texto do religar. Sem DOM no ambiente de teste: regras puras e HTML estático.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import type { CodigoErro } from "./contrato";
import { focoPerdido } from "./foco";
import { devolverFoco, manterFocoNoClique } from "./JanelaPermissao";
import { AvisoSemanal } from "./telas/Aviso";
import { Confirmacao } from "./telas/Confirmacao";
import { ReligarHibernacao, textoErroReligar } from "./telas/Hibernacao";
import { Historico } from "./telas/Historico";
import { Limpando } from "./telas/Limpeza";

const nada = () => {};
const el = (tagName: string, desativado = false) => ({ tagName, matches: () => desativado }) as unknown as Element;

describe("foco perdido", () => {
  it("só conta body, nada ou controle desativado; nunca rouba de outro controle", () => {
    expect(focoPerdido(null)).toBe(true);
    expect(focoPerdido(el("BODY"))).toBe(true);
    expect(focoPerdido(el("BUTTON", true))).toBe(true);
    expect(focoPerdido(el("BUTTON"))).toBe(false);
  });
});

describe("pergunta de parar a limpeza", () => {
  it("o foco começa em Continuar limpando", () => {
    const html = renderToStaticMarkup(
      <Limpando
        progresso={null}
        nomeAtual={null}
        confirmandoCancelar
        onCancelar={nada}
        onConfirmarCancelar={nada}
        onDesistirCancelar={nada}
      />,
    );
    expect(html).toMatch(/<button[^>]*autofocus=""[^>]*>Continuar limpando</i);
    expect(html).not.toMatch(/<button[^>]*autofocus=""[^>]*>Sim, parar/i);
  });
});

describe("clique fora da janela de permissão", () => {
  it("não deixa o clique no fundo levar o foco", () => {
    const preventDefault = vi.fn();
    const janela = {};
    manterFocoNoClique({ target: {}, currentTarget: janela, preventDefault });
    expect(preventDefault).not.toHaveBeenCalled();
    manterFocoNoClique({ target: janela, currentTarget: janela, preventDefault });
    expect(preventDefault).toHaveBeenCalledOnce();
  });
});

describe("erro ao religar a hibernação", () => {
  const incerto = "Não conseguimos confirmar se a hibernação foi ligada.";

  it("só diz que nada mudou quando a permissão foi negada", () => {
    expect(textoErroReligar("admin_negado")).toContain("Nada mudou.");
    expect(textoErroReligar("admin_negado")).not.toContain(incerto);
    for (const codigo of ["interno", "sem_permissao", "nao_implementado", null] as const) {
      expect(textoErroReligar(codigo)).toContain(incerto);
      expect(textoErroReligar(codigo)).not.toContain("Nada mudou.");
    }
  });

  it("código que o contrato ainda não conhece não vira texto quebrado", () => {
    const texto = textoErroReligar("resultado_incerto" as CodigoErro);
    expect(texto).toContain(incerto);
    expect(texto).not.toContain("undefined");
  });

  it("o erro mostrado na tela pode receber o foco", () => {
    const html = renderToStaticMarkup(<ReligarHibernacao estado={{ t: "erro", codigo: "interno" }} onReligar={nada} />);
    expect(html).toMatch(/role="alert" tabindex="-1"/);
    expect(html).toContain(incerto);
  });
});

describe("foco no histórico e na confirmação", () => {
  it("Carregar mais não perde o foco enquanto carrega, e cada item pode recebê-lo", () => {
    const limpeza = {
      limpeza_id: "a",
      estado: "concluida" as const,
      iniciada_em: "2026-12-01T10:00:00Z",
      terminada_em: "2026-12-01T10:01:00Z",
      bytes_liberados: 0,
      bytes_enviados_lixeira: 0,
      itens_apagados: 0,
      itens_pulados: 0,
      itens_com_erro: 0,
      itens_sem_lixeira: 0,
    };
    const html = renderToStaticMarkup(
      <Historico limpezas={[limpeza]} temMais carregandoMais erro={null} onCarregarMais={nada} onVoltar={nada} />,
    );
    expect(html).toMatch(/<button[^>]*aria-disabled="true"[^>]*>Carregando/);
    expect(html).toContain('<li tabindex="-1">');
  });

  it("a confirmação não força o foco em um botão que pode estar fora da vista", () => {
    const html = renderToStaticMarkup(
      <Confirmacao previa={null} erro={null} enviando={false} onVoltar={nada} onConfirmar={nada} onAnalisarDeNovo={nada} />,
    );
    expect(html).not.toContain("autofocus");
  });
});

describe("fechar a janela de permissão", () => {
  const botao = (textContent: string, isConnected = true) => ({ textContent, isConnected, focus: vi.fn() });
  const doc = (botoes: unknown[]) => ({ querySelectorAll: () => botoes }) as unknown as Document;

  it("devolve o foco a quem abriu", () => {
    const quem = botao("Apagar o que marquei");
    devolverFoco(quem, quem.textContent, doc([]));
    expect(quem.focus).toHaveBeenCalled();
  });

  it("botão recriado pela mudança de largura: foca o de mesmo texto", () => {
    const velho = botao("Apagar o que marquei", false);
    const voltar = botao("Voltar para a lista");
    const novo = botao("Apagar o que marquei");
    devolverFoco(velho, velho.textContent, doc([voltar, novo]));
    expect(novo.focus).toHaveBeenCalled();
    expect(voltar.focus).not.toHaveBeenCalled();
    expect(velho.focus).not.toHaveBeenCalled();
  });
});

describe("salvar o aviso semanal", () => {
  it("o botão não é desativado enquanto salva, para o foco ficar nele", () => {
    const estado = {
      config: { ligado: true, dia: "sexta", hora: 18, minuto: 0 },
      agendamento_ativo: true,
      proxima_execucao: null,
      ultimo_resultado: null,
    } as const;
    const html = renderToStaticMarkup(<AvisoSemanal estado={estado} erro={null} salvando onSalvar={nada} onVoltar={nada} />);
    const salvar = html.match(/<button type="submit"[^>]*>/)![0];
    expect(salvar).toContain('aria-disabled="true"');
    expect(salvar).not.toContain(" disabled");
  });
});
