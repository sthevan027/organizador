// Fluxos assíncronos da tela: resposta atrasada, cancelar e o pedido de limpeza.
// Usa um motor falso em que cada resposta só chega quando o teste manda.
import { describe, expect, it } from "vitest";
import type { Motor } from "./comandos";
import { Controle, montarPedidoLimpeza, type OpcoesControle } from "./controle";
import type {
  Analise,
  ErroContrato,
  Item,
  PedidoLimpeza,
  PreviaLimpeza,
  ProgressoAnalise,
  ProgressoLimpeza,
  ResultadoLimpeza,
} from "./contrato";
import { criarMotorExemplo } from "./motorExemplo";

const tick = () => new Promise<void>((r) => setTimeout(r, 0));
const esperar = (ms: number) => new Promise((r) => setTimeout(r, ms));

function adiavel<T>() {
  let ok!: (v: T) => void;
  let falha!: (e: unknown) => void;
  const promessa = new Promise<T>((a, b) => {
    ok = a;
    falha = b;
  });
  return { promessa, ok, falha };
}

const erro = (codigo: ErroContrato["codigo"]): ErroContrato => ({ codigo, item: null });

async function analiseDeExemplo() {
  const base = criarMotorExemplo({ passoMs: 0 });
  const { analise_id } = await base.iniciarAnalise();
  for (let i = 0; i < 300; i++) {
    try {
      return { base, analise: await base.resultadoAnalise(analise_id) };
    } catch {
      await esperar(1);
    }
  }
  throw new Error("sem análise");
}

const progAnalise = (id: string, estado: ProgressoAnalise["estado"]): ProgressoAnalise => ({
  operacao_id: id,
  estado,
  item_atual: null,
  itens_concluidos: 0,
  itens_total: null,
  bytes_encontrados: 0,
  erro: null,
});

const progLimpeza = (id: string, estado: ProgressoLimpeza["estado"]): ProgressoLimpeza => ({
  operacao_id: id,
  estado,
  item_atual: null,
  itens_concluidos: 0,
  itens_total: null,
  bytes_liberados: 0,
  bytes_enviados_lixeira: 0,
  erro: null,
});

interface Mesa {
  c: Controle;
  analise: Analise;
  base: Motor;
  emitirAnalise(p: ProgressoAnalise): void;
  emitirLimpeza(p: ProgressoLimpeza): void;
  tela(): string;
  desligar(): void;
}

async function montar(over: Partial<Motor> = {}, opcoes: OpcoesControle = {}): Promise<Mesa> {
  const { base, analise } = await analiseDeExemplo();
  let aoAnalise: (p: ProgressoAnalise) => void = () => {};
  let aoLimpeza: (p: ProgressoLimpeza) => void = () => {};
  const motor: Motor = {
    ...base,
    iniciarAnalise: async () => ({ analise_id: analise.analise_id }),
    resultadoAnalise: async () => analise,
    ouvirProgressoAnalise: async (cb) => {
      aoAnalise = cb;
      return () => {};
    },
    ouvirProgressoLimpeza: async (cb) => {
      aoLimpeza = cb;
      return () => {};
    },
    ...over,
  };
  const c = new Controle(motor, opcoes);
  const desligar = c.conectar();
  await tick();
  return {
    c,
    analise,
    base,
    emitirAnalise: (p) => aoAnalise(p),
    emitirLimpeza: (p) => aoLimpeza(p),
    tela: () => c.lerEstado().tela.t,
    desligar,
  };
}

async function irParaLista(m: Mesa) {
  await m.c.analisar();
  m.emitirAnalise(progAnalise(m.analise.analise_id, "concluida"));
  await tick();
  expect(m.tela()).toBe("lista");
  m.c.marcarSeguro();
}

/** Prévia de verdade do motor de exemplo, com um item marcado como "será pulado". */
async function previaComPulado(m: Mesa): Promise<PreviaLimpeza> {
  const real = await m.base.previaLimpeza({
    analise_id: m.analise.analise_id,
    codigos: [...m.c.lerEstado().marcados],
  });
  expect(real.itens.length).toBeGreaterThan(1);
  const itens = real.itens.map((i, n) => (n === 0 ? { ...i, sera_pulado: "em_uso" as const } : i));
  const soma = (f: (i: (typeof itens)[number]) => boolean) =>
    itens.filter(f).reduce((s, i) => s + i.tamanho_bytes, 0);
  const lixeira = soma((i) => i.sera_pulado === null && i.destino === "lixeira");
  const definitivos = soma((i) => i.sera_pulado === null && i.destino === "definitivo");
  return {
    ...real,
    itens,
    bytes_para_lixeira: lixeira,
    bytes_definitivos: definitivos,
    bytes_total: lixeira + definitivos,
    bytes_pulados: soma((i) => i.sera_pulado !== null),
    com_admin: [],
  };
}

function bloqueados(a: Analise): Item[] {
  return a.itens.filter((i) => i.bloqueio !== null);
}

describe("resposta atrasada não troca a tela", () => {
  it("verificar que chega na confirmação não volta para a lista", async () => {
    const v = adiavel<Item>();
    const m = await montar({ verificarItem: () => v.promessa });
    await irParaLista(m);
    const alvo = bloqueados(m.analise)[0];
    const pendente = m.c.verificar(alvo.codigo);
    await m.c.irParaConfirmacao();
    expect(m.tela()).toBe("confirmacao");

    v.ok({ ...alvo, estado: "disponivel", bloqueio: null });
    await pendente;
    expect(m.tela()).toBe("confirmacao");
    // O item novo entra na análise mesmo assim, para a lista estar certa quando a pessoa voltar.
    expect(m.c.lerEstado().analise!.itens.find((i) => i.codigo === alvo.codigo)!.bloqueio).toBeNull();
    expect(m.c.lerEstado().verificando.size).toBe(0);
  });

  it("verificar que falha depois de sair da lista não mostra erro nem muda a tela", async () => {
    const v = adiavel<Item>();
    const m = await montar({ verificarItem: () => v.promessa });
    await irParaLista(m);
    const pendente = m.c.verificar(bloqueados(m.analise)[0].codigo);
    await m.c.irParaConfirmacao();
    v.falha(erro("interno"));
    await pendente;
    expect(m.tela()).toBe("confirmacao");
  });

  it("verificar que chega com a limpeza em andamento não esconde a limpeza", async () => {
    const v = adiavel<Item>();
    const m = await montar({
      verificarItem: () => v.promessa,
      limpar: async () => ({ limpeza_id: "l1" }),
    });
    await irParaLista(m);
    const alvo = bloqueados(m.analise)[0];
    const pendente = m.c.verificar(alvo.codigo);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    expect(m.tela()).toBe("limpando");

    v.ok({ ...alvo, estado: "disponivel", bloqueio: null });
    await pendente;
    expect(m.tela()).toBe("limpando");
    // O progresso continua sendo aceito.
    m.emitirLimpeza({ ...progLimpeza("l1", "em_andamento"), itens_concluidos: 2 });
    expect(m.c.lerEstado().progLimpeza?.itens_concluidos).toBe(2);
  });

  it("duas verificações juntas não desfazem uma à outra", async () => {
    const pedidos = new Map<string, ReturnType<typeof adiavel<Item>>>();
    const m = await montar({
      verificarItem: (_id, codigo) => {
        const d = adiavel<Item>();
        pedidos.set(codigo, d);
        return d.promessa;
      },
    });
    await irParaLista(m);
    const a = m.analise.itens.find((i) => i.bloqueio !== null)!;
    const b = m.analise.itens.find((i) => i.bloqueio === null && i.grupo !== "so_para_saber" && i.codigo !== a.codigo)!;
    const pa = m.c.verificar(a.codigo);
    const pb = m.c.verificar(b.codigo);
    expect(m.c.lerEstado().verificando.size).toBe(2);

    // A segunda chega primeiro, a primeira depois: as duas mudanças ficam.
    pedidos.get(b.codigo)!.ok({ ...b, nome: "B novo" });
    await pb;
    pedidos.get(a.codigo)!.ok({ ...a, estado: "disponivel", bloqueio: null, nome: "A novo" });
    await pa;

    const itens = m.c.lerEstado().analise!.itens;
    expect(itens.find((i) => i.codigo === a.codigo)!.nome).toBe("A novo");
    expect(itens.find((i) => i.codigo === b.codigo)!.nome).toBe("B novo");
    expect(m.c.lerEstado().verificando.size).toBe(0);
  });

  it("verificar de uma análise velha não mexe na análise nova", async () => {
    const v = adiavel<Item>();
    const m = await montar({ verificarItem: () => v.promessa });
    await irParaLista(m);
    const alvo = bloqueados(m.analise)[0];
    const pendente = m.c.verificar(alvo.codigo);
    await m.c.analisar();
    v.ok({ ...alvo, nome: "velho" });
    await pendente;
    expect(m.tela()).toBe("analisando");
    expect(m.c.lerEstado().analise).toBeNull();
  });

  it("prévia que chega depois do Voltar não leva a pessoa de volta à confirmação", async () => {
    const p = adiavel<PreviaLimpeza>();
    const m = await montar({ previaLimpeza: () => p.promessa });
    await irParaLista(m);
    const real = await m.base.previaLimpeza({
      analise_id: m.analise.analise_id,
      codigos: [...m.c.lerEstado().marcados],
    });
    const pendente = m.c.irParaConfirmacao();
    m.c.voltarParaLista();
    p.ok(real);
    await pendente;
    expect(m.tela()).toBe("lista");
  });

  it("resultado da análise que chega depois de a análise falhar não abre a lista", async () => {
    const r = adiavel<Analise>();
    const m = await montar({ resultadoAnalise: () => r.promessa });
    await m.c.analisar();
    m.emitirAnalise(progAnalise(m.analise.analise_id, "concluida"));
    m.emitirAnalise({ ...progAnalise(m.analise.analise_id, "falhou"), erro: "interno" });
    expect(m.tela()).toBe("erro_analise");
    r.ok(m.analise);
    await tick();
    expect(m.tela()).toBe("erro_analise");
  });

  it("resultado da limpeza que chega depois de a pessoa sair não troca a tela", async () => {
    const r = adiavel<ResultadoLimpeza>();
    const m = await montar({ resultadoLimpeza: () => r.promessa, limpar: async () => ({ limpeza_id: "l1" }) });
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    m.emitirLimpeza(progLimpeza("l1", "concluida"));
    m.c.irInicio();
    r.falha(erro("interno"));
    await tick();
    expect(m.tela()).toBe("inicio");
  });
});

describe("cancelar", () => {
  it("antes de o id chegar, o pedido espera e vai com o id certo", async () => {
    const chamadas: string[] = [];
    const m = await montar({
      cancelar: async (id) => {
        chamadas.push(id);
        return { operacao_id: id, estado: "cancelando" };
      },
    });
    // Evento de uma análise anterior (outro id) não mexe na análise de agora.
    await m.c.analisar();
    m.emitirAnalise(progAnalise("velha", "cancelada"));
    expect(m.tela()).toBe("analisando");

    const id = adiavel<{ analise_id: string }>();
    const m2 = await montar({
      iniciarAnalise: () => id.promessa,
      cancelar: async (x) => {
        chamadas.push(x);
        return { operacao_id: x, estado: "cancelando" };
      },
    });
    const comecando = m2.c.analisar();
    await m2.c.cancelar();
    expect(chamadas).toEqual([]);
    const t = m2.c.lerEstado().tela;
    expect(t.t === "analisando" && t.cancelando).toBe(true);

    id.ok({ analise_id: "nova" });
    await comecando;
    expect(chamadas).toEqual(["nova"]);
  });

  it("cancelamento recusado avisa e devolve o botão", async () => {
    const m = await montar({
      cancelar: async () => {
        throw erro("operacao_nao_encontrada");
      },
    });
    await m.c.analisar();
    await m.c.cancelar();
    const t = m.c.lerEstado().tela;
    expect(t.t).toBe("analisando");
    if (t.t === "analisando") {
      expect(t.cancelando).toBe(false);
      expect(t.erroCancelar).toBe("operacao_nao_encontrada");
    }
  });

  it("cancelamento da limpeza que falha avisa e a limpeza segue", async () => {
    const m = await montar({
      limpar: async () => ({ limpeza_id: "l1" }),
      cancelar: async () => {
        throw erro("interno");
      },
    });
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    m.c.perguntarCancelarLimpeza(true);
    const pendente = m.c.cancelar();
    // "Parando" aparece na hora, antes de o motor responder.
    const antes = m.c.lerEstado().tela;
    expect(antes.t === "limpando" && antes.cancelando).toBe(true);
    await pendente;
    const t = m.c.lerEstado().tela;
    expect(t.t).toBe("limpando");
    if (t.t === "limpando") {
      expect(t.cancelando).toBe(false);
      expect(t.erroCancelar).toBe("interno");
    }
  });

  it("cancelar a limpeza manda o id da limpeza, não o da análise", async () => {
    const chamadas: string[] = [];
    const m = await montar({
      limpar: async () => ({ limpeza_id: "l7" }),
      cancelar: async (id) => {
        chamadas.push(id);
        return { operacao_id: id, estado: "cancelando" };
      },
    });
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    await m.c.cancelar();
    expect(chamadas).toEqual(["l7"]);
  });
});

describe("pedido de limpeza", () => {
  it("vai só com os códigos que não serão pulados e o total da prévia", async () => {
    const m = await montar();
    await irParaLista(m);
    const previa = await previaComPulado(m);
    let enviado: PedidoLimpeza | null = null;
    const m2 = await montar({
      previaLimpeza: async () => previa,
      limpar: async (pedido) => {
        enviado = pedido;
        return { limpeza_id: "l1" };
      },
    });
    await irParaLista(m2);
    await m2.c.irParaConfirmacao();
    await m2.c.confirmar();

    const pulado = previa.itens.find((i) => i.sera_pulado !== null)!;
    expect(enviado).not.toBeNull();
    const e = enviado as unknown as PedidoLimpeza;
    expect(e.codigos).not.toContain(pulado.codigo);
    expect(e.codigos).toEqual(previa.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo));
    expect(e.confirmacao).toEqual({ confirmado: true, bytes_exibidos: previa.bytes_total });
    expect(previa.bytes_pulados).toBeGreaterThan(0);
  });

  it("o resultado leva os itens que a prévia disse que ficariam de fora", async () => {
    const m = await montar();
    await irParaLista(m);
    let previa = await previaComPulado(m);
    let mesa: Mesa | null = null;
    let id = "";
    const m2 = await montar({
      previaLimpeza: async () => previa,
      limpar: async (pedido) => {
        // A prévia mostrada foi adulterada: o motor de exemplo precisa ter visto os mesmos códigos.
        const base = (mesa as unknown as Mesa).base;
        const { previa_id } = await base.previaLimpeza({ analise_id: pedido.analise_id, codigos: pedido.codigos });
        const r = await base.limpar({ ...pedido, previa_id });
        id = r.limpeza_id;
        return r;
      },
      resultadoLimpeza: async (idPedido) => {
        for (let i = 0; i < 300; i++) {
          try {
            return await (mesa as unknown as Mesa).base.resultadoLimpeza(idPedido);
          } catch {
            await esperar(1);
          }
        }
        throw erro("operacao_nao_encontrada");
      },
    });
    mesa = m2;
    await irParaLista(m2);
    // A prévia tem de ser a do motor que vai limpar.
    previa = await previaComPulado(m2);
    const pulado = previa.itens.find((i) => i.sera_pulado !== null)!;
    await m2.c.irParaConfirmacao();
    await m2.c.confirmar();
    m2.emitirLimpeza(progLimpeza(id, "concluida"));
    for (let i = 0; i < 300 && m2.tela() !== "resultado"; i++) await esperar(1);
    const tela = m2.c.lerEstado().tela;
    expect(tela.t).toBe("resultado");
    if (tela.t !== "resultado") return;
    expect(tela.foraDaLimpeza).toEqual([{ codigo: pulado.codigo, nome: pulado.nome, motivo: pulado.sera_pulado }]);
  });

  it("se tudo seria pulado, não há pedido e nada é enviado", async () => {
    const m = await montar();
    await irParaLista(m);
    const previa = await previaComPulado(m);
    const todos = { ...previa, itens: previa.itens.map((i) => ({ ...i, sera_pulado: "em_uso" as const })) };
    expect(montarPedidoLimpeza("a1", { ...todos, bytes_total: 0 })).toBeNull();

    let chamou = false;
    const m2 = await montar({
      previaLimpeza: async () => ({
        ...todos,
        bytes_total: 0,
        bytes_para_lixeira: 0,
        bytes_definitivos: 0,
        bytes_pulados: todos.itens.reduce((s, i) => s + i.tamanho_bytes, 0),
        com_admin: [],
      }),
      limpar: async () => {
        chamou = true;
        return { limpeza_id: "l1" };
      },
    });
    await irParaLista(m2);
    await m2.c.irParaConfirmacao();
    await m2.c.confirmar();
    expect(chamou).toBe(false);
    expect(m2.tela()).toBe("confirmacao");
  });

  it("erro ao limpar volta para a confirmação com o erro", async () => {
    const m = await montar({
      limpar: async () => {
        throw erro("analise_expirada");
      },
    });
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    const t = m.c.lerEstado().tela;
    expect(t.t === "confirmacao" && t.erro).toBe("analise_expirada");
  });
});

// ---- Tarefa 6: confirmação, expiração, operação em andamento ----

const resultadoVazio = (id: string): ResultadoLimpeza => ({
  limpeza_id: id,
  analise_id: "a",
  estado: "concluida",
  iniciada_em: "2026-01-01T10:00:00Z",
  terminada_em: "2026-01-01T10:01:00Z",
  bytes_anunciados: 0,
  bytes_liberados: 0,
  bytes_enviados_lixeira: 0,
  bytes_nao_apagados: 0,
  apagados: [],
  pulados: [],
  erros: [],
});

async function ateConfirmacao(over: Partial<Motor> = {}) {
  const chamadas: string[] = [];
  const m = await montar({
    limpar: async () => {
      chamadas.push("limpar");
      return { limpeza_id: "l1" };
    },
    ...over,
  });
  await irParaLista(m);
  await m.c.irParaConfirmacao();
  return { m, chamadas };
}

describe("nada é apagado sem confirmação", () => {
  it("ir para a confirmação e voltar não chama limpar", async () => {
    const { m, chamadas } = await ateConfirmacao();
    expect(m.tela()).toBe("confirmacao");
    m.c.voltarParaLista();
    await tick();
    expect(m.tela()).toBe("lista");
    await m.c.irParaConfirmacao();
    m.c.irInicio();
    await tick();
    expect(chamadas).toEqual([]);
  });

  it("com a prévia recusada por análise vencida, confirmar não chama limpar", async () => {
    const { m, chamadas } = await ateConfirmacao({
      previaLimpeza: async () => {
        throw erro("analise_expirada");
      },
    });
    const t = m.c.lerEstado().tela;
    expect(t.t === "confirmacao" && t.erro).toBe("analise_expirada");
    await m.c.confirmar();
    expect(chamadas).toEqual([]);
    expect(m.tela()).toBe("confirmacao");
  });

  it("dois cliques em confirmar chamam limpar uma vez só", async () => {
    const { m, chamadas } = await ateConfirmacao();
    await Promise.all([m.c.confirmar(), m.c.confirmar()]);
    expect(chamadas).toEqual(["limpar"]);
    expect(m.tela()).toBe("limpando");
  });

  it.each(["analise_expirada", "analise_ja_usada", "ja_existe_operacao_em_andamento"] as const)(
    "limpar recusado com %s volta para a confirmação",
    async (codigo) => {
      const { m } = await ateConfirmacao({
        limpar: async () => {
          throw erro(codigo);
        },
      });
      await m.c.confirmar();
      const t = m.c.lerEstado().tela;
      expect(t.t).toBe("confirmacao");
      expect(t.t === "confirmacao" && t.erro).toBe(codigo);
    },
  );
});

describe("operação em andamento", () => {
  it("evento de outra limpeza não mexe na limpeza de agora", async () => {
    const { m } = await ateConfirmacao();
    await m.c.confirmar();
    m.emitirLimpeza(progLimpeza("l1", "em_andamento"));
    m.emitirLimpeza(progLimpeza("outra", "concluida"));
    await tick();
    expect(m.tela()).toBe("limpando");
  });

  it("o fim da limpeza que chega antes da resposta de limpar não perde os itens de fora", async () => {
    const m0 = await montar();
    await irParaLista(m0);
    const previa = await previaComPulado(m0);
    const pulado = previa.itens.find((i) => i.sera_pulado !== null)!;
    const resposta = adiavel<{ limpeza_id: string }>();
    const m = await montar({
      previaLimpeza: async () => previa,
      limpar: () => resposta.promessa,
      resultadoLimpeza: async (x) => resultadoVazio(x),
    });
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    const confirmando = m.c.confirmar();
    m.emitirLimpeza(progLimpeza("l9", "concluida"));
    await tick();
    resposta.ok({ limpeza_id: "l9" });
    await confirmando;
    await tick();
    const t = m.c.lerEstado().tela;
    expect(t.t).toBe("resultado");
    if (t.t !== "resultado") return;
    expect(t.foraDaLimpeza.map((x) => x.codigo)).toEqual([pulado.codigo]);
  });

  it("ao abrir com uma limpeza rodando, volta para limpando e o fim leva ao resultado", async () => {
    const m = await montar({
      operacaoAtual: async () => ({ operacao_id: "l7", tipo: "limpeza", estado: "em_andamento", analise_id: "a" }),
      resultadoLimpeza: async (x) => resultadoVazio(x),
    });
    await m.c.retomar();
    expect(m.tela()).toBe("limpando");
    m.emitirLimpeza(progLimpeza("outra", "concluida"));
    expect(m.tela()).toBe("limpando");
    m.emitirLimpeza(progLimpeza("l7", "concluida"));
    await tick();
    expect(m.tela()).toBe("resultado");
  });

  it("ao abrir com uma análise rodando, volta para analisando", async () => {
    const m = await montar({
      operacaoAtual: async () => ({ operacao_id: "x", tipo: "analise", estado: "cancelando", analise_id: "x" }),
    });
    await m.c.retomar();
    const t = m.c.lerEstado().tela;
    expect(t.t === "analisando" && t.cancelando).toBe(true);
  });

  it("ao abrir sem nada rodando, ou se a pessoa já clicou, não troca a tela", async () => {
    const livre = await montar({ operacaoAtual: async () => null });
    await livre.c.retomar();
    expect(livre.tela()).toBe("inicio");

    const lenta = adiavel<{ operacao_id: string; tipo: "limpeza"; estado: "em_andamento"; analise_id: string }>();
    const m = await montar({ operacaoAtual: () => lenta.promessa });
    const abrindo = m.c.retomar();
    await m.c.analisar();
    lenta.ok({ operacao_id: "l7", tipo: "limpeza", estado: "em_andamento", analise_id: "a" });
    await abrindo;
    expect(m.tela()).toBe("analisando");
  });

  it("aberto pelo aviso: vai direto para a análise, sem confirmar nem marcar nada", async () => {
    let chamadas = 0;
    let limpou = 0;
    const m = await montar({
      abertoPeloAviso: async () => {
        chamadas++;
        return true;
      },
      operacaoAtual: async () => null,
      limpar: async () => {
        limpou++;
        return { limpeza_id: "x" };
      },
    });
    await m.c.retomar();
    await tick();
    expect(chamadas).toBe(1);
    expect(["analisando", "lista"]).toContain(m.tela());
    expect(m.c.lerEstado().marcados.size).toBe(0);
    expect(limpou).toBe(0);
  });

  it("aberto pelo aviso com limpeza rodando: fica na tela da limpeza", async () => {
    const m = await montar({
      abertoPeloAviso: async () => true,
      operacaoAtual: async () => ({ operacao_id: "l7", tipo: "limpeza", estado: "em_andamento", analise_id: "a" }),
    });
    await m.c.retomar();
    expect(m.tela()).toBe("limpando");
  });

  it("abertura normal, ou erro ao ler o aviso, não vai para a análise", async () => {
    const normal = await montar({ abertoPeloAviso: async () => false, operacaoAtual: async () => null });
    await normal.c.retomar();
    expect(normal.tela()).toBe("inicio");
    const quebrado = await montar({
      abertoPeloAviso: async () => {
        throw erro("interno");
      },
      operacaoAtual: async () => null,
    });
    await quebrado.c.retomar();
    expect(quebrado.tela()).toBe("inicio");
  });

  it("evento do aviso com o app aberto: início vai para a análise; lista já aberta não muda", async () => {
    const m = await montar({ operacaoAtual: async () => null });
    m.c.abertoPeloAviso();
    await tick();
    expect(m.tela()).toBe("analisando");
    m.emitirAnalise(progAnalise(m.analise.analise_id, "concluida"));
    await tick();
    expect(m.tela()).toBe("lista");
    m.c.abertoPeloAviso();
    await tick();
    expect(m.tela()).toBe("lista");
  });

  it("o evento do aviso chega pelo motor: início vai para a análise; limpeza rodando fica como está", async () => {
    let evento: () => void = () => {};
    const ouvir = async (cb: () => void) => {
      evento = cb;
      return () => {};
    };
    const livre = await montar({ ouvirAbertoPeloAviso: ouvir, operacaoAtual: async () => null });
    evento();
    await tick();
    expect(livre.tela()).toBe("analisando");

    const limpando = await montar({
      ouvirAbertoPeloAviso: ouvir,
      operacaoAtual: async () => ({ operacao_id: "l7", tipo: "limpeza", estado: "em_andamento", analise_id: "a" }),
    });
    await limpando.c.retomar();
    expect(limpando.tela()).toBe("limpando");
    evento();
    await tick();
    expect(limpando.tela()).toBe("limpando");
  });

  it("erro ao perguntar a operação atual deixa o início como está", async () => {
    const m = await montar({
      operacaoAtual: async () => {
        throw erro("interno");
      },
    });
    await m.c.retomar();
    expect(m.tela()).toBe("inicio");
  });

  it("resultado pedido cedo demais espera e tenta de novo", async () => {
    let n = 0;
    const m = await montar(
      {
        limpar: async () => ({ limpeza_id: "l1" }),
        resultadoLimpeza: async (x) => {
          n += 1;
          if (n < 3) throw erro("limpeza_em_andamento");
          return resultadoVazio(x);
        },
      },
      { esperaResultadoMs: 1 },
    );
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    m.emitirLimpeza(progLimpeza("l1", "concluida"));
    for (let i = 0; i < 100 && m.tela() !== "resultado"; i++) await esperar(2);
    expect(n).toBe(3);
    expect(m.tela()).toBe("resultado");
  });

  it("se a limpeza segue sem fechar, mostra o aviso e deixa tentar de novo", async () => {
    let aberto = false;
    const m = await montar(
      {
        limpar: async () => ({ limpeza_id: "l1" }),
        resultadoLimpeza: async (x) => {
          if (!aberto) throw erro("limpeza_em_andamento");
          return resultadoVazio(x);
        },
      },
      { esperaResultadoMs: 1, tentativasResultado: 3 },
    );
    await irParaLista(m);
    await m.c.irParaConfirmacao();
    await m.c.confirmar();
    m.emitirLimpeza(progLimpeza("l1", "concluida"));
    for (let i = 0; i < 100 && m.tela() !== "erro_limpeza"; i++) await esperar(2);
    const t = m.c.lerEstado().tela;
    expect(t.t === "erro_limpeza" && t.codigo).toBe("limpeza_em_andamento");
    aberto = true;
    m.c.tentarResultadoDeNovo();
    for (let i = 0; i < 100 && m.tela() !== "resultado"; i++) await esperar(2);
    expect(m.tela()).toBe("resultado");
  });
});
