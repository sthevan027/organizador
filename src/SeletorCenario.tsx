import { useState } from "react";
import { CENARIOS, type Cenario, type MotorExemplo } from "./motorExemplo";

/** Só existe na versão com dados de exemplo. Escolhe qual situação simular. */
export function SeletorCenario({ motor }: { motor: MotorExemplo }) {
  const [atual, setAtual] = useState<Cenario>(motor.cenario);
  return (
    <div className="seletor-cenario">
      <label htmlFor="cenario">Situação de exemplo: </label>
      <select
        id="cenario"
        value={atual}
        onChange={(e) => {
          const c = e.target.value as Cenario;
          motor.definirCenario(c);
          setAtual(c);
        }}
      >
        {CENARIOS.map((c) => (
          <option key={c.id} value={c.id}>
            {c.nome}
          </option>
        ))}
      </select>
    </div>
  );
}
