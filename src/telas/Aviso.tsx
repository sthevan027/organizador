// Tela 2.8: Aviso semanal. Só avisa. Nunca apaga.
import { useState } from "react";
import type { CodigoErro, ConfigAvisoSemanal, DiaSemana, EstadoAvisoSemanal } from "../contrato";
import { formatarBytes, formatarDiaHora, duasCasas } from "../formato";
import { DIAS_NA_ORDEM, NOME_DIA, textoErro } from "../textos";
import { Colunas, Caixa } from "./comum";
import { ReligarHibernacao, type EstadoReligar } from "./Hibernacao";

export interface AvisoProps {
  /** `null` enquanto lê. */
  estado: EstadoAvisoSemanal | null;
  erro: CodigoErro | null;
  salvando: boolean;
  onSalvar(config: ConfigAvisoSemanal): void;
  /** Lê a configuração de novo (quando a leitura falhou). */
  onTentarDeNovo?: () => void;
  onVoltar(): void;
  religar?: { estado: EstadoReligar; onReligar(): void };
}

/** Minutos oferecidos; se a configuração atual usa outro, ele aparece também. */
function minutosOferecidos(atual: number): number[] {
  const base = [0, 15, 30, 45];
  return base.includes(atual) ? base : [...base, atual].sort((a, b) => a - b);
}

export function AvisoSemanal({ estado, erro, salvando, onSalvar, onTentarDeNovo, onVoltar, religar }: AvisoProps) {
  const [ligado, setLigado] = useState(estado?.config.ligado ?? false);
  const [dia, setDia] = useState<DiaSemana>(estado?.config.dia ?? "domingo");
  const [hora, setHora] = useState(estado?.config.hora ?? 18);
  const [minuto, setMinuto] = useState(estado?.config.minuto ?? 0);
  // Enquanto a configuração real não chegou, o formulário nem aparece: salvar agora gravaria valores inventados.
  const lendo = estado === null;
  const agendamentoFalhou = estado !== null && estado.config.ligado && !estado.agendamento_ativo;

  return (
    <Colunas rotuladoPor="titulo-aviso">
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
          {lendo ? "Não deu para ler o aviso semanal. " : ""}
          {textoErro(erro)}
          {lendo && onTentarDeNovo ? (
            <>
              {" "}
              <button type="button" className="botao" onClick={onTentarDeNovo}>
                Tentar de novo
              </button>
            </>
          ) : null}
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
          if (!lendo) onSalvar({ ligado, dia, hora, minuto });
        }}
      >
        {/* Enquanto a configuração real não chegou, os campos nem aparecem: valores padrão pareceriam a configuração de verdade. */}
        {lendo ? null : (
        <fieldset className="sem-borda">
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
              {minutosOferecidos(minuto).map((m) => (
                <option key={m} value={m}>
                  {duasCasas(m)}
                </option>
              ))}
            </select>
          </label>
        </p>
        <p className="acoes">
          <button type="submit" className="botao primario" disabled={salvando}>
            {salvando ? "Salvando..." : "Salvar"}
          </button>
        </p>
        </fieldset>
        )}
        <p className="acoes">
          <button type="button" className="botao" onClick={onVoltar}>
            Voltar ao início
          </button>
        </p>
      </form>

      {religar ? (
        <>
          <h2>Hibernação</h2>
          <p>Se você apagou o arquivo de hibernação antes, dá para ligar de novo aqui.</p>
          <ReligarHibernacao estado={religar.estado} onReligar={religar.onReligar} />
        </>
      ) : null}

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
    </Colunas>
  );
}
