// Tela 2.1: Início.
import type { CodigoErro, EstadoAvisoSemanal, ResumoLimpeza } from "../contrato";
import { formatarBytes, formatarDiaHora } from "../formato";
import { NOME_DIA, textoErro } from "../textos";
import { Caixa } from "./comum";

export interface InicioProps {
  /** `undefined` = ainda lendo; `null` = nenhuma limpeza ainda. */
  ultimaLimpeza: ResumoLimpeza | null | undefined;
  /** `true` quando o motor não conseguiu mostrar o histórico. */
  leituraFalhou: boolean;
  aviso: EstadoAvisoSemanal | null | undefined;
  erroAoIniciar: CodigoErro | null;
  onAnalisar(): void;
  onHistorico(): void;
  onAviso(): void;
}

export function textoAviso(a: EstadoAvisoSemanal | null | undefined): string {
  if (a === undefined) return "Lendo o aviso semanal...";
  if (a === null) return "Não deu para ler o aviso semanal.";
  if (!a.config.ligado) return "Aviso semanal: desligado.";
  if (!a.agendamento_ativo) return "Aviso semanal: ligado, mas o Windows não criou o agendamento.";
  const hora = `${String(a.config.hora).padStart(2, "0")}:${String(a.config.minuto).padStart(2, "0")}`;
  const artigo = a.config.dia === "sabado" || a.config.dia === "domingo" ? "todo" : "toda";
  return `Aviso semanal: ligado, ${artigo} ${NOME_DIA[a.config.dia].toLowerCase()} às ${hora}.`;
}

export function Inicio(p: InicioProps) {
  return (
    <section aria-labelledby="titulo-inicio" className="tela">
      <h1 id="titulo-inicio" tabIndex={-1}>
        Organizador
      </h1>
      <p className="lead">
        Veja o que ocupa espaço no disco. Nada é apagado sem a sua aprovação.
      </p>
      {p.erroAoIniciar ? (
        <Caixa tipo="erro" papel="alert">
          {textoErro(p.erroAoIniciar)}
        </Caixa>
      ) : null}
      <p>
        <button type="button" className="primario grande" onClick={p.onAnalisar} autoFocus>
          Analisar o disco
        </button>
      </p>
      <p className="suave">Analisar só olha. Nada é apagado nesta etapa.</p>

      <h2>Última limpeza</h2>
      {p.ultimaLimpeza === undefined ? (
        <p>Lendo...</p>
      ) : p.leituraFalhou ? (
        <p>Não deu para ler o histórico agora.</p>
      ) : p.ultimaLimpeza === null ? (
        <p>Nenhuma limpeza ainda.</p>
      ) : (
        <ul className="lista-simples">
          <li>{formatarDiaHora(p.ultimaLimpeza.terminada_em)}</li>
          <li>Liberado de verdade: {formatarBytes(p.ultimaLimpeza.bytes_liberados)}</li>
          {p.ultimaLimpeza.bytes_enviados_lixeira > 0 ? (
            <li>Enviado para a Lixeira: {formatarBytes(p.ultimaLimpeza.bytes_enviados_lixeira)}</li>
          ) : null}
        </ul>
      )}

      <h2>Aviso semanal</h2>
      <p>{textoAviso(p.aviso)}</p>
      <p className="acoes">
        <button type="button" onClick={p.onHistorico}>
          Ver histórico
        </button>
        <button type="button" onClick={p.onAviso}>
          Configurar aviso semanal
        </button>
      </p>
    </section>
  );
}
