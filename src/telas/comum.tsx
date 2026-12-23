import { createContext, useContext, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Icone, Logo, Mascote } from "../arte";

/** A navegação principal é montada no App e aparece no pé da coluna esquerda. */
export const Navegacao = createContext<ReactNode>(null);

/** As duas colunas: à esquerda marca, resumo, ações e navegação; à direita, o conteúdo que rola. */
export function Colunas({
  lado,
  pe,
  children,
  className = "",
  rotuladoPor,
  onKeyDown,
  peNoFim = false,
}: {
  lado?: ReactNode;
  pe?: ReactNode;
  children?: ReactNode;
  className?: string;
  rotuladoPor?: string;
  onKeyDown?: (e: KeyboardEvent<HTMLElement>) => void;
  /** Em uma coluna só, os botões vêm depois do conteúdo, na tela e na ordem do Tab. */
  peNoFim?: boolean;
}) {
  const nav = useContext(Navegacao);
  const main = useRef<HTMLElement>(null);
  const [umaColuna, setUmaColuna] = useState(false);
  const botaoComFoco = useRef(-1);
  const botoes = () => Array.from(main.current?.querySelectorAll<HTMLElement>(".b-pe button") ?? []);
  // Quem decide quando é uma coluna só é o CSS; aqui só se lê o resultado.
  useLayoutEffect(() => {
    const el = main.current;
    if (!peNoFim || !el) return;
    const medir = () => {
      botaoComFoco.current = botoes().indexOf(document.activeElement as HTMLElement);
      setUmaColuna(getComputedStyle(el).flexDirection === "column");
    };
    medir();
    const observador = new ResizeObserver(medir);
    observador.observe(el);
    return () => observador.disconnect();
  }, [peNoFim]);
  // Mudar os botões de lugar os recria: quem estava num deles continua nele.
  useLayoutEffect(() => {
    botoes()[botaoComFoco.current]?.focus({ preventScroll: true });
  }, [umaColuna]);
  const rodape = pe ? <div className="b-pe">{pe}</div> : null;
  return (
    <main ref={main} className={`b-corpo ${className}`} aria-labelledby={rotuladoPor} onKeyDown={onKeyDown}>
      <div className="b-lado">
        <p className="b-marca">
          <Logo />
          Varrebit
        </p>
        <div className="b-meio">{lado}</div>
        {umaColuna ? null : rodape}
        {nav}
      </div>
      <div className="conteudo">
        <div className="miolo">{children}</div>
      </div>
      {umaColuna ? rodape : null}
    </main>
  );
}

/** Barra em quadradinhos. Sem total, fica sem número inventado. */
export function Barra({ feitos, total, rotulo }: { feitos: number; total: number | null; rotulo: string }) {
  const sem = total === null || total <= 0;
  const n = sem ? 12 : Math.min(total, 20);
  const cheios = sem ? 0 : Math.floor((Math.min(feitos, total) / total) * n);
  return (
    <div
      className={sem ? "barra sem-total" : "barra"}
      role="progressbar"
      aria-label={rotulo}
      {...(sem ? {} : { "aria-valuemin": 0, "aria-valuemax": total, "aria-valuenow": feitos })}
    >
      {Array.from({ length: n }, (_, i) => <i key={i} className={i < cheios ? "cheio" : undefined} />)}
    </div>
  );
}

/** Um quadradinho por 100 MB (no máximo 60): cheio liberou espaço, vazado foi para a Lixeira. */
export function Fita({ liberado, lixeira }: { liberado: number; lixeira: number }) {
  const n = (b: number) => (b <= 0 ? 0 : Math.min(60, Math.max(1, Math.round(b / (100 * 1048576)))));
  return (
    <div className="fita" aria-hidden="true">
      {Array.from({ length: n(liberado) }, (_, i) => <i key={i} />)}
      {Array.from({ length: n(lixeira) }, (_, i) => <i key={`l${i}`} className="l" />)}
    </div>
  );
}

export interface Etapa {
  chave: string;
  nome: string;
  sub?: string;
  temVolta?: boolean;
}

/** Lista de andamento. `atual` marca a linha em que o motor está; o que vem antes já passou. */
export function Etapas({ etapas, atual, comMascote }: { etapas: Etapa[]; atual: number; comMascote: boolean }) {
  const lista = useRef<HTMLOListElement>(null);
  // A lista rola junto, para a parte da vez não sair da vista.
  // Só quando a coluna da direita rola sozinha: no zoom a tela inteira rola, e isso tiraria o Cancelar da vista.
  useEffect(() => {
    const coluna = lista.current?.closest(".conteudo");
    if (!coluna || getComputedStyle(coluna).overflowY === "visible") return;
    lista.current?.querySelector("[aria-current]")?.scrollIntoView({ block: "nearest" });
  }, [atual]);
  return (
    <ol className="b-etapas" ref={lista}>
      {etapas.map((e, i) => {
        const estado = i < atual ? "pronta" : i === atual ? "atual" : "falta";
        return (
          <li key={e.chave} className={`b-etapa ${estado}`} aria-current={i === atual ? "step" : undefined}>
            <span className="b-st" aria-hidden="true">
              {estado === "pronta" ? <Icone nome="visto" /> : <span className="b-quad" />}
            </span>
            <span className="b-nome">
              {e.nome.charAt(0).toUpperCase() + e.nome.slice(1)}
              {estado === "pronta" ? <span className="so-leitor">, já passou</span> : null}
              {e.sub ? (
                <small className={e.temVolta ? "b-sub volta" : "b-sub"}>{e.sub}</small>
              ) : null}
            </span>
            <span className="b-faixa">
              {comMascote && i === atual ? (
                <span className="b-masc">
                  <Mascote t={2} />
                  <i className="b-po" />
                  <i className="b-po" />
                </span>
              ) : null}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

export type TipoSelo = "sem-volta" | "tem-volta" | "estimado" | "admin" | "neutro";

export function Selo({ tipo, children }: { tipo: TipoSelo; children: ReactNode }) {
  return <span className={`selo selo-${tipo}`}>{children}</span>;
}

export function Caixa({
  tipo,
  titulo,
  children,
  papel = "note",
  foco = false,
}: {
  tipo: "info" | "atencao" | "erro" | "exemplo";
  titulo?: string;
  children: ReactNode;
  papel?: "note" | "alert" | "status";
  /** A caixa pode receber o foco quando o botão que o tinha some. */
  foco?: boolean;
}) {
  return (
    <div className={`caixa caixa-${tipo}`} role={papel} {...(foco ? { tabIndex: -1, "data-foco": true } : {})}>
      {tipo === "atencao" || tipo === "erro" ? <Icone nome="alerta" /> : null}
      <div>
        {titulo ? <strong>{titulo} </strong> : null}
        {children}
      </div>
    </div>
  );
}
