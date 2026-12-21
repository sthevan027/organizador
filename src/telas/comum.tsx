import type { ReactNode } from "react";

/** Barra de progresso. Sem total, fica "indeterminada" (sem número inventado). */
export function Barra({ feitos, total, rotulo }: { feitos: number; total: number | null; rotulo: string }) {
  if (total === null || total <= 0) {
    return (
      <div className="barra indeterminada" role="progressbar" aria-label={rotulo}>
        <span />
      </div>
    );
  }
  const pct = Math.min(100, Math.round((feitos / total) * 100));
  return (
    <div
      className="barra"
      role="progressbar"
      aria-label={rotulo}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={feitos}
    >
      <span style={{ width: `${pct}%` }} />
    </div>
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
}: {
  tipo: "info" | "atencao" | "erro" | "exemplo";
  titulo?: string;
  children: ReactNode;
  papel?: "note" | "alert" | "status";
}) {
  return (
    <div className={`caixa caixa-${tipo}`} role={papel}>
      {titulo ? <strong>{titulo} </strong> : null}
      {children}
    </div>
  );
}
