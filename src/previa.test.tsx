// Prévia obrigatória (o motor só aceita a última) e resultado que não dá para confirmar.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { comoErroContrato, type Motor } from "./comandos";
import { Controle } from "./controle";
import type { Analise, CodigoErro, PedidoLimpeza, PreviaLimpeza, ResultadoLimpeza } from "./contrato";
import { criarMotorExemplo, type Cenario } from "./motorExemplo";
import { marcarGrupoSeguro } from "./selecao";
import { Confirmacao } from "./telas/Confirmacao";
import { ReligarHibernacao, textoErroReligar } from "./telas/Hibernacao";
import { ResultadoTela } from "./telas/Limpeza";
import { textoErro, TEXTO_PULO } from "./textos";

const nada = () => {};
const esperar = () => new Promise((r) => setTimeout(r, 1));
const MUDOU = "A lista mudou. Confira de novo antes de limpar.";
const INCERTO = "Não conseguimos confirmar. A operação pode ter mudado algo ou ainda estar em andamento.";

async function analisar(cenario: Cenario = "normal") {
  const motor = criarMotorExemplo({ passoMs: 0, cenario });
  const { analise_id } = await motor.iniciarAnalise();
  for (let i = 0; i < 300; i++) {
    try {
      return { motor, analise: await motor.resultadoAnalise(analise_id) };
    } catch {
      await esperar();
    }
  }
  throw new Error("sem análise");
}

const pedir = (analise: Analise, p: PreviaLimpeza): PedidoLimpeza => ({
  analise_id: analise.analise_id,
  previa_id: p.previa_id,
  codigos: p.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo),
  confirmacao: { confirmado: true, bytes_exibidos: p.bytes_total },
});

const codigoDe = (p: Promise<unknown>) => p.then(() => null, (e) => comoErroContrato(e).codigo);

async function resultadoDe(motor: Motor, id: string): Promise<ResultadoLimpeza> {
  for (let i = 0; i < 300; i++) {
    try {
      return await motor.resultadoLimpeza(id);
    } catch {
      await esperar();
    }
  }
  throw new Error("sem resultado");
}

const confirmacao = (extra: Partial<Parameters<typeof Confirmacao>[0]>) =>
  renderToStaticMarkup(
    <Confirmacao previa={null} erro={null} enviando={false} onVoltar={nada} onConfirmar={nada} onAnalisarDeNovo={nada} {...extra} />,
  );

describe("motor de exemplo: só a última prévia vale", () => {
  it("cada chamada traz um código novo; o antigo é recusado sem gastar a análise", async () => {
    const { motor, analise } = await analisar();
    const codigos = [...marcarGrupoSeguro(analise, new Set())];
    const velha = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos });
    const nova = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos });
    expect(nova.previa_id).not.toBe(velha.previa_id);
    expect(await codigoDe(motor.limpar(pedir(analise, velha)))).toBe("previa_invalida");
    expect(await motor.operacaoAtual()).toBeNull();
    const { limpeza_id } = await motor.limpar(pedir(analise, nova));
    await resultadoDe(motor, limpeza_id);
    expect(await codigoDe(motor.limpar(pedir(analise, nova)))).toBe("analise_ja_usada");
  });
});

describe("prévia recusada na hora de limpar", () => {
  async function ateRecusar() {
    const { motor: base, analise } = await analisar("lista_mudou");
    const enviados: PedidoLimpeza[] = [];
    const c = new Controle({
      ...base,
      iniciarAnalise: async () => ({ analise_id: analise.analise_id }),
      // O progresso diz logo que a análise, já pronta, terminou.
      ouvirProgressoAnalise: async (cb) => {
        base.iniciarAnalise = async () => ({ analise_id: analise.analise_id });
        avisar = () =>
          cb({ operacao_id: analise.analise_id, estado: "concluida", item_atual: null, itens_concluidos: 0, itens_total: null, bytes_encontrados: 0, erro: null });
        return nada;
      },
      limpar: (pedido) => {
        enviados.push(pedido);
        return base.limpar(pedido);
      },
    });
    let avisar = nada;
    c.conectar();
    await esperar();
    await c.analisar();
    avisar();
    await esperar();
    c.marcarSeguro();
    await c.irParaConfirmacao();
    const tela = () => {
      const t = c.lerEstado().tela;
      if (t.t !== "confirmacao") throw new Error(`tela ${t.t}`);
      return t;
    };
    const vista = tela().previa!;
    await c.confirmar();
    return { c, base, tela, vista, enviados };
  }

  it("refaz a prévia, avisa e não limpa sozinha", async () => {
    const { base, tela, vista, enviados } = await ateRecusar();
    expect(enviados.map((p) => p.previa_id)).toEqual([vista.previa_id]);
    expect(tela().refeita).toBe(1);
    expect(tela().erro).toBeNull();
    expect(tela().previa!.previa_id).not.toBe(vista.previa_id);
    await esperar();
    expect(enviados).toHaveLength(1);
    expect(await base.operacaoAtual()).toBeNull();
  });

  it("a nova confirmação manda o código novo e a análise ainda serve", async () => {
    const { c, tela, enviados } = await ateRecusar();
    const nova = tela().previa!;
    await c.confirmar();
    expect(enviados[1]!.previa_id).toBe(nova.previa_id);
    expect(enviados[1]!.confirmacao.bytes_exibidos).toBe(nova.bytes_total);
    expect(c.lerEstado().tela.t).toBe("limpando");
  });

  it("a mensagem é um alerta que recebe foco, e o botão volta a valer com a prévia nova", async () => {
    const { tela } = await ateRecusar();
    const html = confirmacao({ previa: tela().previa, refeita: tela().refeita });
    expect(html).toMatch(new RegExp(`<div[^>]*role="alert"[^>]*tabindex="-1"[^>]*data-foco[^>]*>(?:(?!</div>).)*${MUDOU}`));
    expect(html).not.toMatch(/disabled=""[^>]*>Apagar o que marquei/);
  });

  it("enquanto a prévia nova não chega, o botão de apagar fica desligado", () => {
    const html = confirmacao({ refeita: 1 });
    expect(html).toContain(MUDOU);
    expect(html).toMatch(/disabled=""[^>]*>Apagar o que marquei/);
  });

  it("sem prévia refeita a mensagem não aparece", () => {
    expect(confirmacao({})).not.toContain(MUDOU);
  });
});

describe("resultado que não dá para confirmar", () => {
  async function limpar() {
    const { motor, analise } = await analisar("resultado_incerto");
    const previa = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: ["hibernacao"] });
    const { limpeza_id } = await motor.limpar(pedir(analise, previa));
    return { motor, resultado: await resultadoDe(motor, limpeza_id) };
  }

  it("item pulado: texto próprio, sem afirmar permissão negada, espaço liberado ou que ficou como estava", async () => {
    const { resultado } = await limpar();
    expect(resultado.bytes_liberados).toBe(0);
    const html = renderToStaticMarkup(<ResultadoTela resultado={resultado} onAnalisarDeNovo={nada} onHistorico={nada} />);
    expect(TEXTO_PULO.resultado_incerto).toBe(INCERTO);
    expect(html).toContain(INCERTO);
    expect(html).toContain("<strong>Sem confirmação: 6,0 GB</strong>");
    expect(html).toContain("Nenhuma exclusão foi confirmada.");
    expect(html).not.toContain(TEXTO_PULO.admin_negado);
    expect(html).not.toMatch(/Ficou sem apagar|Nada foi apagado|>ficou /);
  });

  it("religar: o código é reconhecido, com uma frase só e sem 'Nada mudou'", async () => {
    const { motor } = await limpar();
    const codigo = (await codigoDe(motor.religarHibernacao())) as CodigoErro;
    expect(codigo).toBe("resultado_incerto");
    expect(textoErroReligar(codigo)).toBe("Não conseguimos confirmar se a hibernação foi ligada.");
    const html = renderToStaticMarkup(<ReligarHibernacao estado={{ t: "erro", codigo }} onReligar={nada} />);
    expect(html).toContain('role="alert"');
    expect(html).toContain("data-foco");
    expect(html).not.toContain("Nada mudou");
    expect(textoErro(codigo)).not.toContain("Nada mudou");
  });
});
