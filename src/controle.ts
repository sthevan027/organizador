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
  | { t: "confirmacao"; previa: PreviaLimpeza | null; erro: CodigoErro | null; enviando: boolean }
  | { t: "limpando"; confirmandoCancelar: boolean; cancelando: boolean; erroCancelar: CodigoErro | null }
  | { t: "erro_limpeza"; codigo: CodigoErro | null }
  | { t: "resultado"; resultado: ResultadoLimpeza; foraDaLimpeza: ForaDaLimpeza[] }
  | { t: "historico" }
  | { t: "aviso" };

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

/**
 * O pedido de `limpar`: só os códigos que NÃO serão pulados, e o total da prévia.
 * `null` quando tudo seria pulado (a tela não deixa confirmar).
 */
export function montarPedidoLimpeza(analiseId: IdOperacao, previa: PreviaLimpeza): PedidoLimpeza | null {
  const codigos = previa.itens.filter((i) => i.sera_pulado === null).map((i) => i.codigo);
  if (codigos.length === 0) return null;
  return {
    analise_id: analiseId,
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
  /** Itens que a prévia disse que ficariam de fora, ligados à limpeza que os pediu. */
  private fora: { id: IdOperacao; itens: ForaDaLimpeza[] } | null = null;
  private pedidosVerificar = new Map<CodigoItem, number>();

  constructor(private readonly motor: Motor) {}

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
    void this.motor.ouvirProgressoAnalise((p) => this.aoProgressoAnalise(p)).then(guardar);
    void this.motor.ouvirProgressoLimpeza((p) => this.aoProgressoLimpeza(p)).then(guardar);
    return () => {
      vivo = false;
      offs.forEach((o) => o());
    };
  }

  aoProgressoAnalise(p: ProgressoAnalise) {
    if (this.atual.tela.t !== "analisando") return;
    this.mudar({ progAnalise: p });
    if (p.estado === "concluida") void this.carregarAnalise(p.operacao_id);
    else if (p.estado === "falhou") this.ir({ t: "erro_analise", codigo: p.erro });
    else if (p.estado === "cancelada") this.ir({ t: "inicio" });
  }

  aoProgressoLimpeza(p: ProgressoLimpeza) {
    if (this.atual.tela.t !== "limpando") return;
    this.mudar({ progLimpeza: p });
    if (p.estado === "concluida" || p.estado === "cancelada" || p.estado === "falhou") {
      void this.carregarResultado(p.operacao_id);
    }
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
      if (a.itens.length === 0) {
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
    const { analise, marcados } = this.atual;
    if (!analise || this.atual.tela.t !== "lista") return;
    this.ir({ t: "confirmacao", previa: null, erro: null, enviando: false });
    const e = this.epoca;
    try {
      const previa = await this.motor.previaLimpeza({ analise_id: analise.analise_id, codigos: [...marcados] });
      if (!ehPreviaLimpeza(previa)) throw INVALIDA;
      if (!this.mesmaEpoca(e)) return;
      this.mudar({ tela: { t: "confirmacao", previa, erro: null, enviando: false } });
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      this.mudar({ tela: { t: "confirmacao", previa: null, erro: comoErroContrato(erro).codigo, enviando: false } });
    }
  }

  async confirmar() {
    const { analise, tela } = this.atual;
    if (!analise || tela.t !== "confirmacao" || tela.previa === null) return;
    const previa = tela.previa;
    const pedido = montarPedidoLimpeza(analise.analise_id, previa);
    if (pedido === null) return;
    this.ir(
      { t: "limpando", confirmandoCancelar: false, cancelando: false, erroCancelar: null },
      { progLimpeza: null },
    );
    const e = this.epoca;
    const op: Operacao = { id: null, cancelarPedido: false };
    this.op = op;
    try {
      const { limpeza_id } = await this.motor.limpar(pedido);
      if (!this.mesmaEpoca(e)) return;
      this.fora = {
        id: limpeza_id,
        itens: previa.itens
          .filter((i) => i.sera_pulado !== null)
          .map((i) => ({ codigo: i.codigo, nome: i.nome, motivo: i.sera_pulado! })),
      };
      await this.operacaoComecou(op, limpeza_id, e);
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      this.ir({ t: "confirmacao", previa, erro: comoErroContrato(erro).codigo, enviando: false });
    }
  }

  private async carregarResultado(id: IdOperacao) {
    const e = this.epoca;
    try {
      const r = await this.motor.resultadoLimpeza(id);
      if (!ehResultadoLimpeza(r)) throw INVALIDA;
      if (!this.mesmaEpoca(e)) return;
      this.ir({ t: "resultado", resultado: r, foraDaLimpeza: this.fora?.id === id ? this.fora.itens : [] });
    } catch (erro) {
      if (!this.mesmaEpoca(e)) return;
      this.ir({ t: "erro_limpeza", codigo: comoErroContrato(erro).codigo });
    }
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
