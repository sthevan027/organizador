// Mapa em blocos do grupo escolhido. É apoio do mouse: tudo o que está aqui também está na lista.
import { Fragment, useEffect, useRef, useState, type CSSProperties } from "react";
import type { CodigoItem } from "./contrato";
import { formatarBytes } from "./formato";

export interface Folha {
  codigo: CodigoItem;
  nome: string;
  bytes: number;
  marcado: boolean;
  lixeira: boolean;
}

export const CEL = 14;
const LADO = CEL - 2;
const FURO = 4;
const MENOR = 0.5; // bloco sem marcar: metade do tamanho
const ALCA = Math.ceil((CEL - LADO * MENOR) / MENOR); // área de clique do bloco pequeno

/** Um bloco por 100 MB; item pequeno ganha ao menos um. */
export const blocos = (bytes: number) => (bytes <= 0 ? 0 : Math.max(1, Math.round(bytes / (100 * 1048576))));

const ROTULO = "Mapa do grupo. Cada bloco vale perto de 100 MB.";

export function Mapa({
  folhas,
  saber,
  alvo,
  onApontar,
  onEscolher,
}: {
  folhas: readonly Folha[];
  saber: boolean;
  alvo: readonly string[];
  onApontar(codigos: readonly string[]): void;
  onEscolher(codigo: CodigoItem): void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [largura, setLargura] = useState(560);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(() => setLargura(el.clientWidth || 560));
    obs.observe(el);
    return () => obs.disconnect();
  }, []);

  const colunas = Math.max(1, Math.floor((largura + CEL - LADO) / CEL));
  const meio = (LADO - FURO) / 2;
  let n = 0;
  const grupos = folhas.map((f, i) => {
    const classes = [saber && "saber", f.lixeira && !saber && "lixo", f.marcado && !saber && "m", alvo.includes(f.codigo) && "alvo", i % 2 === 1 && "b"];
    const quadros = Array.from({ length: blocos(f.bytes) }, () => {
      const x = (n % colunas) * CEL;
      const y = Math.floor(n / colunas) * CEL;
      n += 1;
      return (
        <Fragment key={n}>
          {saber ? (
            <rect x={x + 0.5} y={y + 0.5} width={LADO - 1} height={LADO - 1} />
          ) : (
            <rect x={x} y={y} width={LADO} height={LADO} />
          )}
          {f.lixeira && !saber ? <rect className="furo" x={x + meio} y={y + meio} width={FURO} height={FURO} /> : null}
        </Fragment>
      );
    });
    return (
      <g
        key={f.codigo}
        data-folha={f.codigo}
        className={classes.filter(Boolean).join(" ")}
        onPointerEnter={() => onApontar([f.codigo])}
        onPointerLeave={() => onApontar([])}
        onClick={() => onEscolher(f.codigo)}
      >
        {quadros}
      </g>
    );
  });
  const largo = Math.max(1, Math.min(n, colunas) * CEL - (CEL - LADO));
  const alto = Math.max(1, Math.ceil(n / colunas) * CEL);
  const apontados = folhas.filter((f) => alvo.includes(f.codigo));

  return (
    <>
      <div ref={ref} className="mapa">
        <svg
          width={largo}
          height={alto}
          viewBox={`0 0 ${largo} ${alto}`}
          style={{ "--menor": MENOR, "--alca": ALCA } as CSSProperties}
          role="img"
          aria-label={ROTULO}
        >
          {grupos}
        </svg>
      </div>
      <p className="b-leg suave">
        {saber ? (
          <span>
            <i className="b-sq saber" />
            Só para saber
          </span>
        ) : (
          <>
            <span>
              <i className="b-sq sim" />
              Marcado, libera espaço
            </span>
            <span>
              <i className="b-sq lix" />
              Marcado, vai para a Lixeira
            </span>
            <span>
              <i className="b-sq sem" />
              Sem marcar
            </span>
          </>
        )}
        <span className="b-dica">
          {apontados.length
            ? `${apontados.map((f) => f.nome).join(", ")}, ${formatarBytes(apontados.reduce((t, f) => t + f.bytes, 0))}`
            : "Cada bloco vale perto de 100 MB."}
        </span>
      </p>
    </>
  );
}
