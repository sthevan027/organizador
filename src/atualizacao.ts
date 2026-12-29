// Procura e instalação de versão nova, fora do React para poder ser testado.
import { comoErroContrato, type Motor } from "./comandos";
import { ehEstadoAtualizacao, type CodigoErro, type ProgressoAtualizacao } from "./contrato";

export interface VersaoNova {
  versao: string;
  novidades: string;
}

export type FaseAtualizacao =
  | { t: "nao_procurou" }
  | { t: "procurando" }
  | { t: "em_dia" }
  | { t: "erro_procura" }
  /** `mudou`: saiu outra versão depois do clique, e a pessoa precisa confirmar de novo. */
  | ({ t: "disponivel"; mudou?: boolean } & VersaoNova)
  | ({ t: "baixando"; baixado: number; total: number | null } & VersaoNova)
  | ({ t: "instalando" } & VersaoNova)
  | ({ t: "erro_instalar"; codigo: CodigoErro } & VersaoNova);

export interface EstadoVersao {
  /** `null` enquanto o motor não disse qual é. */
  versaoAtual: string | null;
  fase: FaseAtualizacao;
  /** A pessoa escolheu "Depois": o aviso do Início some até fechar o app. */
  adiada: boolean;
}

export function instalandoAtualizacao(fase: FaseAtualizacao): boolean {
  return fase.t === "baixando" || fase.t === "instalando";
}

export class Atualizacao {
  private atual: EstadoVersao = { versaoAtual: null, fase: { t: "nao_procurou" }, adiada: false };
  private ouvintes = new Set<() => void>();
  /** Resolve quando o canal de progresso está ligado. */
  private pronto: Promise<void> = Promise.resolve();

  constructor(private readonly motor: Motor) {}

  assinar = (ouvinte: () => void) => {
    this.ouvintes.add(ouvinte);
    return () => void this.ouvintes.delete(ouvinte);
  };

  lerEstado = () => this.atual;

  private mudar(parte: Partial<EstadoVersao>) {
    this.atual = { ...this.atual, ...parte };
    for (const o of this.ouvintes) o();
  }

  conectar(): () => void {
    let desligar: (() => void) | null = null;
    let fechado = false;
    this.pronto = this.motor
      .ouvirProgressoAtualizacao((p) => this.receber(p))
      .then((d) => {
        if (fechado) d();
        else desligar = d;
      })
      .catch(() => {});
    return () => {
      fechado = true;
      desligar?.();
    };
  }

  private receber({ baixado, total }: ProgressoAtualizacao) {
    const fase = this.atual.fase;
    if (fase.t !== "baixando") return;
    const { versao, novidades } = fase;
    const acabou = total !== null && total > 0 && baixado >= total;
    this.mudar({
      fase: acabou ? { t: "instalando", versao, novidades } : { t: "baixando", versao, novidades, baixado, total },
    });
  }

  /** `automatica`: ao abrir o app. Não mostra "procurando" nem erro. */
  async procurar(automatica: boolean): Promise<void> {
    const antes = this.atual.fase.t;
    if (antes === "procurando" || instalandoAtualizacao(this.atual.fase)) return;
    if (!automatica) this.mudar({ fase: { t: "procurando" } });
    // A procura ao abrir só vale se a pessoa não pediu outra enquanto isso.
    const vale = () => !automatica || this.atual.fase.t === "nao_procurou";
    try {
      const r = await this.motor.procurarAtualizacao(automatica);
      if (!ehEstadoAtualizacao(r)) throw new Error("resposta inesperada");
      if (!vale()) return;
      if (r.situacao === "disponivel") {
        this.mudar({
          versaoAtual: r.versao_atual,
          fase: { t: "disponivel", versao: r.versao_nova ?? "", novidades: r.novidades ?? "" },
          adiada: automatica && this.atual.adiada,
        });
      } else if (r.situacao === "em_dia") {
        this.mudar({ versaoAtual: r.versao_atual, fase: { t: "em_dia" } });
      } else {
        this.mudar({ versaoAtual: r.versao_atual, ...(automatica ? {} : { fase: { t: "erro_procura" } }) });
      }
    } catch {
      if (!automatica) this.mudar({ fase: { t: "erro_procura" } });
    }
  }

  /** Só a partir do clique da pessoa. */
  async instalar(): Promise<void> {
    const fase = this.atual.fase;
    if (fase.t !== "disponivel" && fase.t !== "erro_instalar") return;
    const { versao, novidades } = fase;
    this.mudar({ fase: { t: "baixando", versao, novidades, baixado: 0, total: null } });
    try {
      await this.pronto;
      await this.motor.instalarAtualizacao(versao);
      this.mudar({ fase: { t: "instalando", versao, novidades } });
    } catch (e) {
      const codigo = comoErroContrato(e).codigo;
      if (codigo !== "atualizacao_mudou") {
        this.mudar({ fase: { t: "erro_instalar", codigo, versao, novidades } });
        return;
      }
      this.mudar({ fase: { t: "nao_procurou" } });
      await this.procurar(false);
      const nova = this.lerEstado().fase;
      if (nova.t === "disponivel") this.mudar({ fase: { ...nova, mudou: true } });
    }
  }

  adiar() {
    this.mudar({ adiada: true });
  }
}
