import { describe, expect, it } from "vitest";
import { ehAnalise, ehPreviaLimpeza, ehResultadoLimpeza, type Analise } from "./contrato";
import { criarMotorExemplo, itensDeExemplo, type Cenario } from "./motorExemplo";
import {
  alternar,
  marcarGrupoSeguro,
  podeMarcar,
  proximoIndice,
  totaisMarcados,
  unidadesMarcaveis,
} from "./selecao";

async function analisar(cenario: Cenario = "normal"): Promise<{ motor: ReturnType<typeof criarMotorExemplo>; analise: Analise }> {
  const motor = criarMotorExemplo({ passoMs: 0, cenario });
  const { analise_id } = await motor.iniciarAnalise();
  for (let i = 0; i < 200; i++) {
    try {
      const analise = await motor.resultadoAnalise(analise_id);
      return { motor, analise };
    } catch {
      await new Promise((r) => setTimeout(r, 1));
    }
  }
  throw new Error("análise de exemplo não terminou");
}

describe("dados de exemplo", () => {
  it("passam no guarda do contrato e não têm nomes ou caminhos reais", async () => {
    const { analise } = await analisar();
    expect(ehAnalise(analise)).toBe(true);
    const texto = JSON.stringify(analise);
    expect(texto).not.toMatch(/sthevan|Users\\\\[A-Za-z]/i);
    for (const m of texto.matchAll(/[A-Z]:\\\\[^"]*/g)) expect(m[0].startsWith("C:\\\\Exemplo")).toBe(true);
    expect(itensDeExemplo().length).toBeGreaterThan(5);
  });

  it("só o grupo Seguro vem marcado e itens bloqueados nunca vêm marcados", async () => {
    const { analise } = await analisar();
    for (const i of analise.itens) {
      if (i.vem_marcado) {
        expect(i.grupo).toBe("seguro");
        expect(i.bloqueio).toBeNull();
      }
    }
    expect(analise.itens.some((i) => i.vem_marcado)).toBe(true);
  });
});

describe("seleção", () => {
  it("item bloqueado e 'só para saber' não podem ser marcados", async () => {
    const { analise } = await analisar();
    const bloq = analise.itens.find((i) => i.estado === "bloqueado")!;
    const saber = analise.itens.find((i) => i.grupo === "so_para_saber")!;
    expect(podeMarcar(analise, bloq.codigo)).toBe(false);
    expect(podeMarcar(analise, saber.codigo)).toBe(false);
    expect(alternar(analise, new Set(), bloq.codigo).size).toBe(0);
    expect(alternar(analise, new Set(), saber.codigo).size).toBe(0);
  });

  it("Ctrl+A marca só o grupo Seguro", async () => {
    const { analise } = await analisar();
    const marcados = marcarGrupoSeguro(analise, new Set());
    expect(marcados.size).toBeGreaterThan(0);
    for (const i of analise.itens) {
      for (const c of unidadesMarcaveis(analise, i)) {
        if (marcados.has(c)) expect(i.grupo).toBe("seguro");
      }
    }
  });

  it("nunca soma o que é apagado de vez com o que vai para a Lixeira", async () => {
    const { analise } = await analisar();
    const todos = new Set(analise.itens.flatMap((i) => unidadesMarcaveis(analise, i)));
    const t = totaisMarcados(analise, todos);
    expect(t.definitivo).toBeGreaterThan(0);
    expect(t.lixeira).toBeGreaterThan(0);
    expect(t).not.toHaveProperty("total");
  });

  it("navega com setas, Home e End", () => {
    expect(proximoIndice(5, 0, "ArrowDown")).toBe(1);
    expect(proximoIndice(5, 0, "ArrowUp")).toBe(0);
    expect(proximoIndice(5, 2, "Home")).toBe(0);
    expect(proximoIndice(5, 2, "End")).toBe(4);
  });
});

describe("motor de exemplo", () => {
  it("cenário vazio devolve análise válida sem itens", async () => {
    const { analise } = await analisar("vazio");
    expect(ehAnalise(analise)).toBe(true);
    expect(analise.itens.length).toBe(0);
  });

  it("prévia e limpeza simulada respeitam o contrato e separam os totais", async () => {
    const { motor, analise } = await analisar();
    const marcados = [...marcarGrupoSeguro(analise, new Set())];
    const previa = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: marcados });
    expect(ehPreviaLimpeza(previa)).toBe(true);
    const { limpeza_id } = await motor.limpar({
      analise_id: analise.analise_id,
      previa_id: previa.previa_id,
      codigos: marcados,
      confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total },
    });
    let r;
    for (let i = 0; i < 200 && !r; i++) {
      try {
        r = await motor.resultadoLimpeza(limpeza_id);
      } catch {
        await new Promise((x) => setTimeout(x, 1));
      }
    }
    expect(ehResultadoLimpeza(r)).toBe(true);
  });

  it("só aceita os itens e o código da última prévia", async () => {
    const { motor, analise } = await analisar();
    const codigos = [...marcarGrupoSeguro(analise, new Set())];
    const outro = analise.itens.flatMap((i) => unidadesMarcaveis(analise, i)).find((c) => !codigos.includes(c))!;
    const deOutro = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: [outro] });
    const antiga = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos });
    const nova = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos });
    const liberados = nova.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo);
    const pedido = {
      analise_id: analise.analise_id,
      previa_id: nova.previa_id,
      codigos: liberados,
      confirmacao: { confirmado: true, bytes_exibidos: nova.bytes_total },
    };
    const recusa = { codigo: "previa_invalida" };
    await expect(motor.limpar({ ...pedido, previa_id: antiga.previa_id })).rejects.toMatchObject(recusa);
    const confirmacao = { confirmado: true, bytes_exibidos: deOutro.bytes_total };
    await expect(motor.limpar({ ...pedido, codigos: [outro], confirmacao })).rejects.toMatchObject(recusa);
    await expect(motor.limpar(pedido)).resolves.toBeTruthy();
  });
  it("recusa limpar se o total mostrado não bate", async () => {
    const { motor, analise } = await analisar();
    const marcados = [...marcarGrupoSeguro(analise, new Set())];
    const previa = await motor.previaLimpeza({ analise_id: analise.analise_id, codigos: marcados });
    await expect(
      motor.limpar({
        analise_id: analise.analise_id,
        previa_id: previa.previa_id,
        codigos: marcados,
        confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total + 1 },
      }),
    ).rejects.toMatchObject({ codigo: "confirmacao_divergente" });
  });
});

describe("o exemplo recusa como o motor", () => {
  const codigoDe = (p: Promise<unknown>) => p.then(() => "aceitou", (e: { codigo: string }) => e.codigo);
  const previaDe = (id: string) => ({ analise_id: id, codigos: ["temporarios_usuario"] });
  const fim = () => new Promise((r) => setTimeout(r, 120));

  it("análise em andamento, cancelada ou com falha", async () => {
    const motor = criarMotorExemplo({ passoMs: 2 });
    const { analise_id } = await motor.iniciarAnalise();
    const pedido = { ...previaDe(analise_id), previa_id: "x", confirmacao: { confirmado: true, bytes_exibidos: 0 } };
    for (const p of [
      motor.resultadoAnalise(analise_id),
      motor.previaLimpeza(previaDe(analise_id)),
      motor.limpar(pedido),
      motor.verificarItem(analise_id, "temporarios_usuario"),
    ])
      expect(await codigoDe(p)).toBe("analise_em_andamento");
    await motor.cancelar(analise_id);
    await fim();
    expect(await codigoDe(motor.resultadoAnalise(analise_id))).toBe("operacao_cancelada");
    expect(await codigoDe(motor.previaLimpeza(previaDe(analise_id)))).toBe("operacao_cancelada");
    expect((await motor.cancelar(analise_id)).estado).toBe("cancelada");

    motor.definirCenario("erro_analise");
    const falha = await motor.iniciarAnalise();
    await fim();
    expect(await codigoDe(motor.resultadoAnalise(falha.analise_id))).toBe("interno");
  });

  it("ordem do limpar, limpeza em andamento e cancelar o que já terminou", async () => {
    const { motor, analise } = await analisar();
    const id = analise.analise_id;
    expect((await motor.cancelar(id)).estado).toBe("concluida");
    const previa = await motor.previaLimpeza(previaDe(id));
    const pedido = {
      ...previaDe(id),
      previa_id: previa.previa_id,
      confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total },
    };
    const errado = { ...pedido, previa_id: "outra", confirmacao: { confirmado: true, bytes_exibidos: 1 } };
    expect(await codigoDe(motor.limpar({ ...errado, codigos: [] }))).toBe("nenhum_item_selecionado");
    expect(await codigoDe(motor.limpar(errado))).toBe("confirmacao_divergente");
    expect(await codigoDe(motor.limpar({ ...pedido, previa_id: "outra" }))).toBe("previa_invalida");
    const { limpeza_id } = await motor.limpar(pedido);
    expect(await codigoDe(motor.resultadoLimpeza(limpeza_id))).toBe("limpeza_em_andamento");
    expect(await codigoDe(motor.limpar(pedido))).toBe("analise_ja_usada");
    await fim();
    expect((await motor.cancelar(limpeza_id)).estado).toBe("concluida");
    expect(await codigoDe(motor.cancelar("nao_existe"))).toBe("operacao_nao_encontrada");
  });

  it("horário inválido e ação de item", async () => {
    const motor = criarMotorExemplo({ passoMs: 0 });
    for (const [hora, minuto] of [[24, 0], [0, 60], [-1, 0]] as const)
      expect(await codigoDe(motor.avisoSemanal({ ligado: true, dia: "sexta", hora, minuto }))).toBe("configuracao_invalida");
    expect((await motor.lerAvisoSemanal()).config.ligado).toBe(false);
    expect(await codigoDe(motor.executarAcaoItem({ analise_id: "a", codigo: "programa_grande_01", acao: "abrir_desinstalar" }))).toBe(
      "nao_implementado",
    );
  });
});
