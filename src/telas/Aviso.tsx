// Tela 2.8: Aviso semanal. Só avisa. Nunca apaga.
import { useState } from "react";
import type { CodigoErro, ConfigAvisoSemanal, DiaSemana, EstadoAvisoSemanal } from "../contrato";
import { formatarBytes, formatarDiaHora, duasCasas } from "../formato";
import { DIAS_NA_ORDEM, NOME_DIA, textoErro } from "../textos";
import { Caixa } from "./comum";

export interface AvisoProps {
  /** `null` enquanto lê. */
  estado: EstadoAvisoSemanal | null;
  erro: CodigoErro | null;
  salvando: boolean;
  onSalvar(config: ConfigAvisoSemanal): void;
  onVoltar(): void;
}

export function AvisoSemanal({ estado, erro, salvando, onSalvar, onVoltar }: AvisoProps) {
  const [ligado, setLigado] = useState(estado?.config.ligado ?? false);
  const [dia, setDia] = useState<DiaSemana>(estado?.config.dia ?? "domingo");
  const [hora, setHora] = useState(estado?.config.hora ?? 18);
  const [minuto, setMinuto] = useState(estado?.config.minuto ?? 0);
  const agendamentoFalhou = estado !== null && estado.config.ligado && !estado.agendamento_ativo;

  return (
    <section aria-labelledby="titulo-aviso" className="tela">
      <h1 id="titulo-aviso" tabIndex={-1}>
        Aviso semanal
      </h1>
      <p>
        Uma vez por semana o app olha o disco e avisa quanto dá para limpar.{" "}
        <strong>Ele só avisa. Nunca apaga nada sozinho.</strong>
      </p>
      {estado === null && !erro ? <p role="status">Carregando...</p> : null}
      {erro ? (
        <Caixa tipo="erro" papel="alert">
          {textoErro(erro)}
        </Caixa>
      ) : null}
      {agendamentoFalhou ? (
        <Caixa tipo="erro" papel="alert">
          {textoErro("agendamento_falhou")} O aviso semanal está desligado.
        </Caixa>
      ) : null}

      <form
        onSubmit={(e) => {
          e.preventDefault();
          onSalvar({ ligado, dia, hora, minuto });
        }}
      >
        <p>
          <label>
            <input type="checkbox" role="switch" checked={ligado} onChange={(e) => setLigado(e.target.checked)} /> Ligar o
            aviso semanal
          </label>
        </p>
        <p className="campos">
          <label>
            Dia{" "}
            <select value={dia} disabled={!ligado} onChange={(e) => setDia(e.target.value as DiaSemana)}>
              {DIAS_NA_ORDEM.map((d) => (
                <option key={d} value={d}>
                  {NOME_DIA[d]}
                </option>
              ))}
            </select>
          </label>
          <label>
            Hora{" "}
            <select value={hora} disabled={!ligado} onChange={(e) => setHora(Number(e.target.value))}>
              {Array.from({ length: 24 }, (_, h) => (
                <option key={h} value={h}>
                  {duasCasas(h)}
                </option>
              ))}
            </select>
          </label>
          <label>
            Minuto{" "}
            <select value={minuto} disabled={!ligado} onChange={(e) => setMinuto(Number(e.target.value))}>
              {[0, 15, 30, 45].map((m) => (
                <option key={m} value={m}>
                  {duasCasas(m)}
                </option>
              ))}
            </select>
          </label>
        </p>
        <p className="acoes">
          <button type="submit" className="primario" disabled={salvando || estado === null}>
            {salvando ? "Salvando..." : "Salvar"}
          </button>
          <button type="button" onClick={onVoltar}>
            Voltar ao início
          </button>
        </p>
      </form>

      {estado ? (
        <ul className="lista-simples">
          <li>
            Próxima verificação:{" "}
            {estado.proxima_execucao && estado.agendamento_ativo ? formatarDiaHora(estado.proxima_execucao) : "nenhuma"}
          </li>
          <li>
            Última verificação:{" "}
            {estado.ultimo_resultado
              ? `${formatarDiaHora(estado.ultimo_resultado.executado_em)}, achou ${formatarBytes(estado.ultimo_resultado.bytes_encontrados)}`
              : "ainda não aconteceu"}
          </li>
        </ul>
      ) : null}
    </section>
  );
}
