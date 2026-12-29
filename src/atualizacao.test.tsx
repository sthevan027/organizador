// Atualização dentro do app. Sem DOM: estado puro, motor de exemplo e HTML estático.
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { Atualizacao, type EstadoVersao } from "./atualizacao";
import type { Motor } from "./comandos";
import { ehEstadoAtualizacao, ehErroContrato } from "./contrato";
import { criarMotorExemplo, type Cenario } from "./motorExemplo";
import { AvisoVersao, TelaAtualizacao, VersaoNoPe, type Bloqueio } from "./telas/Atualizacao";

const nada = () => {};

function montar(cenario: Cenario) {
  const motor = criarMotorExemplo({ passoMs: 0, cenario });
  const atualizacao = new Atualizacao(motor);
  atualizacao.conectar();
  return { motor, atualizacao };
}

const estado = (fase: EstadoVersao["fase"], adiada = false): EstadoVersao => ({ versaoAtual: "2.0.0", fase, adiada });
const nova = { versao: "2.1.0", novidades: "Primeira linha" };

const tela = (fase: EstadoVersao["fase"], bloqueio: Bloqueio = null) =>
  renderToStaticMarkup(<TelaAtualizacao estado={estado(fase)} bloqueio={bloqueio} onProcurar={nada} onAtualizar={nada} />);
const aviso = (e: EstadoVersao, bloqueio: Bloqueio = null) =>
  renderToStaticMarkup(<AvisoVersao estado={e} bloqueio={bloqueio} onAtualizar={nada} onDepois={nada} />);

describe("procurar atualização", () => {
  it("ao abrir, mostra a versão nova", async () => {
    const { atualizacao } = montar("atualizacao");
    await atualizacao.procurar(true);
    expect(atualizacao.lerEstado()).toMatchObject({ versaoAtual: "2.0.1", fase: { t: "disponivel", versao: "2.1.0" } });
  });

  it("ao abrir, sem internet não mostra erro; no botão mostra", async () => {
    const { atualizacao } = montar("atualizacao_sem_internet");
    await atualizacao.procurar(true);
    expect(atualizacao.lerEstado()).toMatchObject({ versaoAtual: "2.0.1", fase: { t: "nao_procurou" } });
    const pedido = atualizacao.procurar(false);
    expect(atualizacao.lerEstado().fase.t).toBe("procurando");
    await pedido;
    expect(atualizacao.lerEstado().fase.t).toBe("erro_procura");
  });

  it("motor sem o comando: silêncio ao abrir, erro no botão", async () => {
    const motor = {
      procurarAtualizacao: () => Promise.reject({ codigo: "interno", item: null }),
    } as unknown as Motor;
    const atualizacao = new Atualizacao(motor);
    await atualizacao.procurar(true);
    expect(atualizacao.lerEstado().fase.t).toBe("nao_procurou");
    await atualizacao.procurar(false);
    expect(atualizacao.lerEstado().fase.t).toBe("erro_procura");
  });

  it("em dia", async () => {
    const { atualizacao } = montar("normal");
    await atualizacao.procurar(false);
    expect(atualizacao.lerEstado().fase.t).toBe("em_dia");
  });

  it("'Depois' esconde o aviso; procurar pelo botão mostra de novo", async () => {
    const { atualizacao } = montar("atualizacao");
    await atualizacao.procurar(true);
    atualizacao.adiar();
    expect(aviso(atualizacao.lerEstado())).not.toContain("Atualizar agora");
    await atualizacao.procurar(false);
    expect(aviso(atualizacao.lerEstado())).toContain("Atualizar agora");
  });
});

describe("instalar atualização", () => {
  it("baixa com progresso e passa para instalando", async () => {
    const { motor, atualizacao } = montar("atualizacao");
    await atualizacao.procurar(false);
    const fases: string[] = [];
    atualizacao.assinar(() => fases.push(atualizacao.lerEstado().fase.t));
    await atualizacao.instalar();
    expect(fases[0]).toBe("baixando");
    expect(atualizacao.lerEstado().fase.t).toBe("instalando");
    await expect(motor.iniciarAnalise()).rejects.toMatchObject({ codigo: "atualizacao_em_andamento" });
  });

  it("permissão negada: erro com tentar de novo", async () => {
    const { atualizacao } = montar("atualizacao_negada");
    await atualizacao.procurar(false);
    await atualizacao.instalar();
    const fase = atualizacao.lerEstado().fase;
    expect(fase).toMatchObject({ t: "erro_instalar", codigo: "admin_negado" });
    const html = tela(fase);
    expect(html).toContain("Você não deu permissão ao Windows.");
    expect(html).toContain("Tentar de novo");
  });

  it("não instala sem ter encontrado versão nova", async () => {
    const { atualizacao } = montar("normal");
    await atualizacao.instalar();
    expect(atualizacao.lerEstado().fase.t).toBe("nao_procurou");
  });

  it("saiu outra versão depois do clique: nada instala até a pessoa confirmar de novo", async () => {
    const { atualizacao } = montar("atualizacao_mudou");
    await atualizacao.procurar(false);
    expect(atualizacao.lerEstado().fase).toMatchObject({ t: "disponivel", versao: "2.1.0" });
    await atualizacao.instalar();
    const fase = atualizacao.lerEstado().fase;
    expect(fase).toMatchObject({ t: "disponivel", versao: "2.2.0", mudou: true });
    expect(tela(fase)).toContain("A versão disponível mudou antes da instalação, então nada foi instalado.");
    expect(tela(fase)).toContain("A versão 2.2.0 está disponível.");
    await atualizacao.instalar();
    expect(atualizacao.lerEstado().fase).toMatchObject({ t: "instalando", versao: "2.2.0" });
  });

  it("o motor de exemplo recusa durante uma análise", async () => {
    const motor = criarMotorExemplo({ passoMs: 5, cenario: "atualizacao" });
    await motor.iniciarAnalise();
    await expect(motor.instalarAtualizacao("2.1.0")).rejects.toMatchObject({ codigo: "atualizacao_bloqueada_por_operacao" });
  });
});

describe("telas da atualização", () => {
  it("as novidades são texto puro, nunca HTML nem link", () => {
    const html = tela({ t: "disponivel", versao: "2.1.0", novidades: '<a href="https://exemplo.invalid">clique</a>' });
    expect(html).toContain("&lt;a href=");
    expect(html).not.toContain("<a ");
  });

  it("o aviso do Início traz versão, novidades e as duas escolhas", () => {
    const html = aviso(estado({ t: "disponivel", ...nova }));
    for (const texto of ["Versão 2.1.0 disponível", "Primeira linha", "Atualizar agora", "Depois", "pedir permissão"])
      expect(html).toContain(texto);
    expect(html).not.toContain("<dialog");
  });

  it("sem versão nova, o Início não mostra nada visível", () => {
    expect(aviso(estado({ t: "em_dia" }))).not.toContain("<section");
  });

  it("cada estado tem o seu texto", () => {
    expect(tela({ t: "procurando" })).toContain("Procurando atualização...");
    expect(tela({ t: "em_dia" })).toContain("Você já está na versão mais nova.");
    expect(tela({ t: "erro_procura" })).toContain("Não consegui verificar agora");
    const baixando = tela({ t: "baixando", ...nova, baixado: 10, total: 20 });
    expect(baixando).toContain('aria-valuenow="10"');
    expect(baixando).toContain("fechar e reabrir");
    expect(baixando).not.toContain("<button");
    expect(tela({ t: "baixando", ...nova, baixado: 10, total: null })).toContain("sem-total");
    expect(tela({ t: "instalando", ...nova })).toContain("Instalando a versão 2.1.0...");
  });

  it("bloqueia com o motivo durante análise e limpeza", () => {
    for (const [bloqueio, motivo] of [
      ["analise", "espere a análise terminar"],
      ["limpeza", "espere a limpeza terminar"],
    ] as const) {
      const pe = renderToStaticMarkup(
        <VersaoNoPe estado={estado({ t: "em_dia" })} bloqueio={bloqueio} onProcurar={nada} onVer={nada} />,
      );
      expect(pe).toContain('aria-disabled="true"');
      expect(pe).toContain(motivo);
      expect(tela({ t: "disponivel", ...nova }, bloqueio)).toContain('aria-disabled="true"');
    }
  });
});

describe("contrato da atualização", () => {
  it("aceita só respostas completas e os códigos novos", () => {
    expect(ehEstadoAtualizacao({ situacao: "em_dia", versao_atual: "2.0.0" })).toBe(true);
    expect(ehEstadoAtualizacao({ situacao: "disponivel", versao_atual: "2.0.0" })).toBe(false);
    expect(ehEstadoAtualizacao({ situacao: "outra", versao_atual: "2.0.0" })).toBe(false);
    for (const codigo of [
      "atualizacao_bloqueada_por_operacao",
      "atualizacao_em_andamento",
      "atualizacao_indisponivel",
      "atualizacao_recusada",
      "atualizacao_mudou",
    ])
      expect(ehErroContrato({ codigo, item: null })).toBe(true);
  });
});
