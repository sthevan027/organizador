// Tela 2.1: Início.
import { Mascote } from "../arte";
import type { ReactNode } from "react";
import type { CodigoErro, EstadoAvisoSemanal, ResumoLimpeza } from "../contrato";
import { formatarBytes, formatarDiaHora } from "../formato";
import { NOME_DIA, textoErro } from "../textos";
import { Caixa, Colunas } from "./comum";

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
  /** Aviso de versão nova, quando houver. */
  versaoNova?: ReactNode;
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
    <Colunas
      rotuladoPor="titulo-inicio"
      lado={
        <>
          <section className="b-bloco">
            <h2>Última limpeza</h2>
            {p.ultimaLimpeza === undefined ? (
              <p>Lendo...</p>
            ) : p.leituraFalhou ? (
              <p>Não deu para ler o histórico agora.</p>
            ) : p.ultimaLimpeza === null ? (
              <p>Nenhuma limpeza ainda.</p>
            ) : (
              <>
                <p>{formatarDiaHora(p.ultimaLimpeza.terminada_em)}</p>
                <p>Liberado de verdade: {formatarBytes(p.ultimaLimpeza.bytes_liberados)}</p>
                {p.ultimaLimpeza.bytes_enviados_lixeira > 0 ? (
                  <p>Enviado para a Lixeira: {formatarBytes(p.ultimaLimpeza.bytes_enviados_lixeira)}</p>
                ) : null}
              </>
            )}
            <button type="button" className="texto-botao" onClick={p.onHistorico}>
              Ver histórico
            </button>
          </section>
          <section className="b-bloco">
            <h2>Aviso semanal</h2>
            <p>{textoAviso(p.aviso)}</p>
            <button type="button" className="texto-botao" onClick={p.onAviso}>
              Configurar aviso semanal
            </button>
          </section>
        </>
      }
    >
      <div className="b-abre">
        <h1 id="titulo-inicio" tabIndex={-1}>
          Varrebit
        </h1>
        <p className="frase">Veja o que ocupa espaço no disco. Nada é apagado sem a sua aprovação.</p>
        {p.erroAoIniciar ? (
          <Caixa tipo="erro" papel="alert">
            {textoErro(p.erroAoIniciar)}
          </Caixa>
        ) : null}
        <p>
          <button type="button" className="botao primario grande" onClick={p.onAnalisar} autoFocus>
            Analisar o disco
          </button>
        </p>
        <p className="suave">Analisar só olha. Nada é apagado nesta etapa.</p>
        {p.versaoNova}
        <Mascote />
      </div>
    </Colunas>
  );
}
