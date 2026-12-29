// Fluxo da análise e da limpeza, fora do React para poder ser testado.
//
// Regra de ouro: toda resposta que chega depois do pedido só vale se a pessoa
// ainda estiver na mesma tela e na mesma análise. Quem muda de tela muda a
// "época"; a resposta que saiu de uma época antiga é descartada.
import { comoErroContrato, type Motor } from "./comandos";
import {
  codigosMarcadosDeInicio,
  ehAnalise,
  ehItem,
  ehOperacaoAtual,
  ehPreviaLimpeza,
  ehResultadoLimpeza,
  type Analise,
  type CodigoErro,
  type CodigoItem,
  type IdOperacao,
  type MotivoPulo,
  type PedidoLimpeza,
  type PreviaLimpeza,
  type ProgressoAnalise,
  type ProgressoLimpeza,
  type ResultadoLimpeza,
} from "./contrato";
import {
  alternar,
  marcarGrupoSeguro,
  podeMarcar,
  removerInvalidas,
  soAviso,
  substituirItem,
  type Marcados,
} from "./selecao";

/** Item que a prévia já avisou que seria pulado. Fica só na tela; não entra em nenhuma soma. */
export interface ForaDaLimpeza {
  codigo: CodigoItem;
  nome: string;
  motivo: MotivoPulo;
}

export type Tela =
  | { t: "inicio" }
  | { t: "analisando"; cancelando: boolean; erroCancelar: CodigoErro | null }
  | { t: "erro_analise"; codigo: CodigoErro | null }
  | { t: "vazio" }
  | { t: "lista"; erro: CodigoErro | null }
  | {
      t: "confirmacao";
      previa: PreviaLimpeza | null;
      erro: CodigoErro | null;
      enviando: boolean;
      /** Quantas vezes a prévia foi refeita porque o motor não aceitou a anterior. */
      refeita?: number;
    }
  | { t: "limpando"; confirmandoCancelar: boolean; cancelando: boolean; erroCancelar: CodigoErro | null }
  | { t: "erro_limpeza"; codigo: CodigoErro | null; limpezaId: IdOperacao | null }
  | { t: "resultado"; resultado: ResultadoLimpeza; foraDaLimpeza: ForaDaLimpeza[] }
  | { t: "historico" }
  | { t: "aviso" }
  | { t: "atualizacao" };

export interface EstadoControle {
  tela: Tela;
  analise: Analise | null;
  marcados: Marcados;
  verificando: ReadonlySet<CodigoItem>;
  progAnalise: ProgressoAnalise | null;
  progLimpeza: ProgressoLimpeza | null;
  erroInicio: CodigoErro | null;
}

/** Telas em que só dá para esperar ou parar. */
export const SEM_NAV: readonly Tela["t"][] = ["analisando", "limpando"];

const INVALIDA = { codigo: "interno", item: null } as const;

export interface OpcoesControle {
  /** Espera entre duas tentativas de ler o resultado de uma limpeza que ainda não fechou. */
  esperaResultadoMs?: number;
  /** Quantas vezes tentar antes de mostrar "ainda em andamento". */
  tentativasResultado?: number;
}

/**
 * O pedido de `limpar`: só os códigos que NÃO serão pulados, e o total da prévia.
 * `null` quando tudo seria pulado (a tela não deixa confirmar).
 */
export function montarPedidoLimpeza(analiseId: IdOperacao, previa: PreviaLimpeza): PedidoLimpeza | null {
  const codigos = previa.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo);
  if (codigos.length === 0) return null;
  return {
    analise_id: analiseId,
    previa_id: previa.previa_id,
    codigos,
    confirmacao: { confirmado: true, bytes_exibidos: previa.bytes_total },
  };
}

/** A operação em andamento e um eventual pedido de cancelar que ainda espera o id. */
interface Operacao {
  id: IdOperacao | null;
  cancelarPedido: boolean;
}

export class Controle {
  private atual: EstadoControle = {
    tela: { t: "inicio" },
    analise: null,
    marcados: new Set(),
    verificando: new Set(),
    progAnalise: null,
    progLimpeza: null,
    erroInicio: null,
  };
  private ouvintes = new Set<() => void>();
  private epoca = 0;
  private op: Operacao = { id: null, cancelarPedido: false };
  /**
   * Itens que a prévia disse que ficariam de fora, ligados à limpeza que os pediu.
   * O id é `null` até o motor dizer qual é (o evento pode chegar antes da resposta).
   */
  private fora: { id: IdOperacao | null; itens: ForaDaLimpeza[] } | null = null;
  /** Resolve quando os dois canais de progresso estão ligados. */
  private prontos: Promise<void> = Promise.resolve();
  private carregandoResultado: IdOperacao | null = null;
  private pedidosVerificar = new Map<CodigoItem, number>();

  constructor(
    private readonly motor: Motor,
    private readonly opcoes: OpcoesControle = {},
  ) {}

  // ---- Estado para o React (useSyncExternalStore) ----

  readonly lerEstado = (): EstadoControle => this.atual;

  readonly assinar = (aviso: () => void): (() => void) => {
    this.ouvintes.add(aviso);
    return () => {
      this.ouvintes.delete(aviso);
    };
  };

  private mudar(parte: Partial<EstadoControle>) {
    this.atual = { ...this.atual, ...parte };
    this.ouvintes.forEach((o) => o());
  }

  /** Muda a tela. Trocar de tela invalida as respostas que ainda estão a caminho. */
  private ir(tela: Tela, parte: Partial<EstadoControle> = {}) {
    if (tela.t !== this.atual.tela.t) this.epoca += 1;
    this.mudar({ ...parte, tela });
  }

  private mesmaEpoca(e: number): boolean {
    return e === this.epoca;
  }

  // ---- Eventos do motor ----

  /** Liga os eventos de progresso. Devolve a função que desliga. */
  conectar(): () => void {
    let vivo = true;
    const offs: Array<() => void> = [];
    const guardar = (off: () => void) => (vivo ? offs.push(off) : off());
    const ligar = (pedido: Promise<() => void>) => pedido.then(guardar).catch(() => {});
    this.prontos = Promise.all([
      ligar(this.motor.ouvirProgressoAnalise((p) => this.aoProgressoAnalise(p))),
      ligar(this.motor.ouvirProgressoLimpeza((p) => this.aoProgressoLimpeza(p))),
      ligar(this.motor.ouvirAbertoPeloAviso(() => this.abertoPeloAviso())),
    ]).then(() => {});
    return () => {
      vivo = false;
      offs.forEach((o) => o());
    };
  }

  /**
   * O evento é da operação que a tela espera? Enquanto o id não chegou, o primeiro
   * evento diz qual é. Depois disso, evento de outra operação é ignorado.
   */
  private eventoDaOperacao(id: IdOperacao): boolean {
    const op = this.op;
    if (op.id !== null) return op.id === id;
    op.id = id;
    if (this.fora !== null && this.fora.id === null) this.fora.id = id;
    if (op.cancelarPedido) void this.enviarCancelamento(op, id, this.epoca);
    return true;
  }

  aoProgressoAnalise(p: ProgressoAnalise) {
    if (this.atual.tela.t !== "analisando") return;
    if (!this.eventoDaOperacao(p.operacao_id)) return;
    this.mudar({ progAnalise: p });
    if (p.estado === "concluida") void this.carregarAnalise(p.operacao_id);
    else if (p.estado === "falhou") this.ir({ t: "erro_analise", codigo: p.erro });
    else if (p.estado === "cancelada") this.ir({ t: "inicio" });
  }

  aoProgressoLimpeza(p: ProgressoLimpeza) {
    if (this.atual.tela.t !== "limpando") return;
    if (!this.eventoDaOperacao(p.operacao_id)) return;
    this.mudar({ progLimpeza: p });
    if (p.estado === "concluida" || p.estado === "cancelada" || p.estado === "falhou") {
      void this.carregarResultado(p.operacao_id);
    }
  }

  /**
   * Ao abrir o app: se o motor ainda tem uma análise ou limpeza em andamento,
   * a tela volta para ela em vez de mostrar o início. Liga os eventos antes de
   * perguntar, para não perder o fim da operação entre uma coisa e outra.
   */
  async retomar() {
    if (this.atual.tela.t !== "inicio") return;
    const e = this.epoca;
    await this.prontos;
    if (!this.mesmaEpoca(e) || this.atual.tela.t !== "inicio") return;
    // Ler consome: o motor só devolve true uma vez por abertura. Se der erro, abre normal.
    let peloAviso = false;
    try {
      peloAviso = (await this.motor.abertoPeloAviso()) === true;
    } catch {
      peloAviso = false;
    }
    if (!this.mesmaEpoca(e) || this.atual.tela.t !== "inicio") return;
    let op;
    try {
      op = await this.motor.operacaoAtual();
    } catch {
      op = null;
    }
    if (!this.mesmaEpoca(e) || this.atual.tela.t !== "inicio") return;
    if (!ehOperacaoAtual(op) || (op.estado !== "em_andamento" && op.estado !== "cancelando")) {
      // Nada rodando: aberto pelo aviso, vai direto para a análise (nunca para a confirmação, nada pré-marcado).
      if (peloAviso) void this.analisar();
      return;
    }
    this.op = { id: op.operacao_id, cancelarPedido: false };
    const cancelando = op.estado === "cancelando";
    if (op.tipo === "analise") {
      this.ir(
        { t: "analisando", cancelando, erroCancelar: null },
        { erroInicio: null, progAnalise: null, analise: null, marcados: new Set() },
      );
    } else {
      this.fora = null;
      this.ir(
        { t: "limpando", confirmandoCancelar: false, cancelando, erroCancelar: null },
        { progLimpeza: null },
      );
    }
  }

  /**
   * O app já aberto foi chamado pelo aviso. Só leva à análise, e só de telas em que isso não atrapalha:
   * limpeza rodando, confirmação, lista com marcações e resultado ficam como estão.
   */
  abertoPeloAviso() {
    const t = this.atual.tela.t;
    if (t === "inicio" || t === "historico" || t === "aviso" || t === "vazio") void this.analisar();
  }

  // ---- Navegação simples ----

  irInicio() {
    this.ir({ t: "inicio" }, { analise: null });
  }

  irHistorico() {
    this.ir({ t: "historico" });
  }

  irAviso() {
    this.ir({ t: "aviso" });
  }

  irAtualizacao() {
    this.ir({ t: "atualizacao" });
  }

  voltarParaLista() {
    this.ir({ t: "lista", erro: null });
  }

  // ---- Análise ----

  async analisar() {
    this.verificandoLimpar();
    this.ir(
      { t: "analisando", cancelando: false, erroCancelar: null },
      { erroInicio: null, progAnalise: null, analise: null, marcados: new Set() },
    );
    const e = this.epoca;
    const op: Operacao = { id: null, cancelarPedido: false };
    this.op = op;
    try {
      const { analise_id } = await this.motor.iniciarAnalise();
      if (!this.mesmaEpoca(e)) return;
      await this.operacaoComecou(op, analise_id, e);
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      const codigo = comoErroContrato(erro).codigo;
      if (codigo === "ja_existe_operacao_em_andamento") this.ir({ t: "inicio" }, { erroInicio: codigo });
      else this.ir({ t: "erro_analise", codigo });
    }
  }

  private async carregarAnalise(id: IdOperacao) {
    const e = this.epoca;
    try {
      const a = await this.motor.resultadoAnalise(id);
      if (!ehAnalise(a)) throw INVALIDA;
      if (!this.mesmaEpoca(e)) return;
      this.verificandoLimpar();
      if (a.itens.every(soAviso)) {
        this.ir({ t: "vazio" }, { analise: a, marcados: new Set() });
        return;
      }
      const marcados = new Set(codigosMarcadosDeInicio(a).filter((c) => podeMarcar(a, c)));
      this.ir({ t: "lista", erro: null }, { analise: a, marcados });
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      this.ir({ t: "erro_analise", codigo: comoErroContrato(erro).codigo });
    }
  }

  // ---- Cancelar (análise e limpeza) ----

  /**
   * Para a operação em andamento. A tela mostra "parando" na hora. Se o id da
   * operação ainda não chegou, o pedido espera por ele; se o motor recusar, a
   * pessoa é avisada e o botão volta.
   */
  async cancelar() {
    const t = this.atual.tela;
    if (t.t !== "analisando" && t.t !== "limpando") return;
    const e = this.epoca;
    const op = this.op;
    op.cancelarPedido = true;
    if (t.t === "analisando") this.mudar({ tela: { t: "analisando", cancelando: true, erroCancelar: null } });
    else this.mudar({ tela: { t: "limpando", confirmandoCancelar: false, cancelando: true, erroCancelar: null } });
    if (op.id !== null) await this.enviarCancelamento(op, op.id, e);
  }

  /** Pergunta "parar a limpeza?" (primeiro clique). */
  perguntarCancelarLimpeza(confirmandoCancelar: boolean) {
    const t = this.atual.tela;
    if (t.t !== "limpando" || t.cancelando) return;
    this.mudar({ tela: { ...t, confirmandoCancelar } });
  }

  private async operacaoComecou(op: Operacao, id: IdOperacao, e: number) {
    // Um evento pode ter chegado antes da resposta e já ter dito o id (e mandado o cancelamento).
    if (op.id !== null) return;
    op.id = id;
    if (op.cancelarPedido) await this.enviarCancelamento(op, id, e);
  }

  private async enviarCancelamento(op: Operacao, id: IdOperacao, e: number) {
    try {
      await this.motor.cancelar(id);
    } catch (erro) {
      if (op !== this.op || !this.mesmaEpoca(e)) return;
      op.cancelarPedido = false;
      const codigo = comoErroContrato(erro).codigo;
      const t = this.atual.tela;
      if (t.t === "analisando") this.mudar({ tela: { t: "analisando", cancelando: false, erroCancelar: codigo } });
      else if (t.t === "limpando") {
        this.mudar({ tela: { t: "limpando", confirmandoCancelar: false, cancelando: false, erroCancelar: codigo } });
      }
    }
  }

  // ---- Confirmação e limpeza ----

  async irParaConfirmacao() {
    if (!this.atual.analise || this.atual.tela.t !== "lista") return;
    await this.pedirPrevia();
  }

  /** Abre a confirmação e pede uma prévia nova. Nunca limpa: quem limpa é o clique em `confirmar`. */
  private async pedirPrevia(refeita?: number) {
    const { analise, marcados } = this.atual;
    if (!analise) return;
    const aviso = refeita === undefined ? {} : { refeita };
    this.ir({ t: "confirmacao", previa: null, erro: null, enviando: false, ...aviso });
    const e = this.epoca;
    try {
      const previa = await this.motor.previaLimpeza({ analise_id: analise.analise_id, codigos: [...marcados] });
      if (!ehPreviaLimpeza(previa)) throw INVALIDA;
      if (!this.mesmaEpoca(e)) return;
      this.mudar({ tela: { t: "confirmacao", previa, erro: null, enviando: false, ...aviso } });
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      const codigo = comoErroContrato(erro).codigo;
      this.mudar({ tela: { t: "confirmacao", previa: null, erro: codigo, enviando: false, ...aviso } });
    }
  }

  async confirmar() {
    const { analise, tela } = this.atual;
    if (!analise || tela.t !== "confirmacao" || tela.previa === null) return;
    const previa = tela.previa;
    const pedido = montarPedidoLimpeza(analise.analise_id, previa);
    if (pedido === null) return;
    // Guardado antes de chamar: o fim da limpeza pode chegar antes da resposta de `limpar`.
    this.fora = {
      id: null,
      itens: previa.itens
        .filter((i) => i.sera_pulado !== null)
        .map((i) => ({ codigo: i.codigo, nome: i.nome, motivo: i.sera_pulado! })),
    };
    this.ir(
      { t: "limpando", confirmandoCancelar: false, cancelando: false, erroCancelar: null },
      { progLimpeza: null },
    );
    const e = this.epoca;
    const op: Operacao = { id: null, cancelarPedido: false };
    this.op = op;
    try {
      const { limpeza_id } = await this.motor.limpar(pedido);
      if (this.fora !== null && this.fora.id === null) this.fora.id = limpeza_id;
      if (!this.mesmaEpoca(e)) return;
      await this.operacaoComecou(op, limpeza_id, e);
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      this.fora = null;
      const codigo = comoErroContrato(erro).codigo;
      // A prévia que a pessoa viu não vale mais: some da tela e vem outra, para confirmar de novo.
      if (codigo === "previa_invalida") await this.pedirPrevia((tela.refeita ?? 0) + 1);
      else this.ir({ t: "confirmacao", previa, erro: codigo, enviando: false });
    }
  }

  /**
   * Lê o resultado da limpeza. Se o motor ainda não fechou o registro
   * (`limpeza_em_andamento`), espera um pouco e tenta de novo.
   */
  private async carregarResultado(id: IdOperacao) {
    if (this.carregandoResultado === id) return;
    this.carregandoResultado = id;
    const e = this.epoca;
    const tentativas = this.opcoes.tentativasResultado ?? 10;
    const espera = this.opcoes.esperaResultadoMs ?? 500;
    try {
      for (let n = 1; ; n++) {
        try {
          const r = await this.motor.resultadoLimpeza(id);
          if (!ehResultadoLimpeza(r)) throw INVALIDA;
          if (!this.mesmaEpoca(e)) return;
          this.ir({ t: "resultado", resultado: r, foraDaLimpeza: this.fora?.id === id ? this.fora.itens : [] });
          return;
        } catch (erro) {
          if (!this.mesmaEpoca(e)) return;
          const codigo = comoErroContrato(erro).codigo;
          if (codigo === "limpeza_em_andamento" && n < tentativas) {
            await new Promise((r) => setTimeout(r, espera));
            if (!this.mesmaEpoca(e)) return;
            continue;
          }
          this.ir({ t: "erro_limpeza", codigo, limpezaId: id });
          return;
        }
      }
    } finally {
      if (this.carregandoResultado === id) this.carregandoResultado = null;
    }
  }

  /** "Tentar de novo" na tela de erro do resultado. */
  tentarResultadoDeNovo() {
    const t = this.atual.tela;
    if (t.t !== "erro_limpeza" || t.limpezaId === null) return;
    const id = t.limpezaId;
    this.ir({ t: "limpando", confirmandoCancelar: false, cancelando: false, erroCancelar: null });
    void this.carregarResultado(id);
  }

  // ---- Itens da lista ----

  alternar(codigo: CodigoItem) {
    const { analise, marcados } = this.atual;
    if (analise) this.mudar({ marcados: alternar(analise, marcados, codigo) });
  }

  marcarSeguro() {
    const { analise, marcados } = this.atual;
    if (analise) this.mudar({ marcados: marcarGrupoSeguro(analise, marcados) });
  }

  /** Verifica de novo um item bloqueado. Várias verificações podem andar juntas. */
  async verificar(codigo: CodigoItem) {
    const a0 = this.atual.analise;
    if (!a0) return;
    const analiseId = a0.analise_id;
    const n = (this.pedidosVerificar.get(codigo) ?? 0) + 1;
    this.pedidosVerificar.set(codigo, n);
    this.mudar({ verificando: new Set(this.atual.verificando).add(codigo) });
    const vigente = () =>
      this.atual.analise?.analise_id === analiseId && this.pedidosVerificar.get(codigo) === n;
    try {
      const novo = await this.motor.verificarItem(analiseId, codigo);
      if (!ehItem(novo)) throw INVALIDA;
      if (!vigente()) return;
      // Usa a análise de agora, não a de quando foi clicado: outra verificação pode ter chegado antes.
      const atualizada = substituirItem(this.atual.analise!, novo);
      const parte: Partial<EstadoControle> = {
        analise: atualizada,
        marcados: removerInvalidas(atualizada, this.atual.marcados),
      };
      if (this.atual.tela.t === "lista") this.mudar({ ...parte, tela: { t: "lista", erro: null } });
      else this.mudar(parte);
    } catch (erro) {
      if (vigente() && this.atual.tela.t === "lista") {
        this.mudar({ tela: { t: "lista", erro: comoErroContrato(erro).codigo } });
      }
    } finally {
      if (this.pedidosVerificar.get(codigo) === n && this.atual.analise?.analise_id === analiseId) {
        const v = new Set(this.atual.verificando);
        v.delete(codigo);
        this.mudar({ verificando: v });
      }
    }
  }

  async abrirDesinstalar(codigo: CodigoItem) {
    const analise = this.atual.analise;
    if (!analise) return;
    const e = this.epoca;
    try {
      await this.motor.executarAcaoItem({ analise_id: analise.analise_id, codigo, acao: "abrir_desinstalar" });
    } catch (erro) {
      if (!this.mesmaEpoca(e) || this.atual.analise?.analise_id !== analise.analise_id) return;
      if (this.atual.tela.t === "lista") this.mudar({ tela: { t: "lista", erro: comoErroContrato(erro).codigo } });
    }
  }

  private verificandoLimpar() {
    this.pedidosVerificar.clear();
    this.mudar({ verificando: new Set() });
  }
}
