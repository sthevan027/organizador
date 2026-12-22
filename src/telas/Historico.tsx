// Tela 2.7: Histórico.
import { useEffect, useRef } from "react";
import type { CodigoErro, EstadoOperacao, ResumoLimpeza } from "../contrato";
import { focoPerdido } from "../foco";
import { contar, formatarBytes, formatarDiaHora } from "../formato";
import { textoErro } from "../textos";
import { Caixa, Colunas, Fita } from "./comum";

export interface HistoricoProps {
  /** `null` enquanto lê a primeira página. */
  limpezas: ResumoLimpeza[] | null;
  local: "d" | "pasta_do_app" | null;
  temMais: boolean;
  carregandoMais: boolean;
  erro: CodigoErro | null;
  onCarregarMais(): void;
  onVoltar(): void;
}

const NOME_ESTADO: Record<EstadoOperacao, string> = {
  em_andamento: "em andamento",
  cancelando: "parando",
  concluida: "concluída",
  cancelada: "parada no meio",
  falhou: "não terminou",
};

export function Historico(p: HistoricoProps) {
  const lista = useRef<HTMLUListElement>(null);
  const mais = useRef<HTMLButtonElement>(null);
  const antes = useRef(p.limpezas?.length ?? 0);
  // Depois de "Carregar mais", o foco vai para o primeiro item novo (se a pessoa não saiu dali).
  useEffect(() => {
    const total = p.limpezas?.length ?? 0;
    const tinha = antes.current;
    antes.current = total;
    if (tinha === 0 || total <= tinha) return;
    const ativo = document.activeElement;
    if (focoPerdido(ativo) || ativo === mais.current) (lista.current?.children[tinha] as HTMLElement | undefined)?.focus();
  }, [p.limpezas]);
  return (
    <Colunas rotuladoPor="titulo-historico">
      <h1 id="titulo-historico" tabIndex={-1}>
        Histórico
      </h1>
      {p.local === "pasta_do_app" ? (
        <Caixa tipo="info">O histórico está guardado na pasta do app, porque o disco D: não está disponível.</Caixa>
      ) : null}
      {p.erro ? (
        <Caixa tipo="erro" papel="alert">
          {textoErro(p.erro)}
        </Caixa>
      ) : null}
      {p.limpezas === null && !p.erro ? <p role="status">Carregando...</p> : null}
      {p.limpezas !== null && p.limpezas.length === 0 ? <p>Nenhuma limpeza ainda.</p> : null}
      {p.limpezas && p.limpezas.length > 0 ? (
        <ul className="registros" ref={lista}>
          {p.limpezas.map((l) => (
            <li key={l.limpeza_id} tabIndex={-1}>
              <span className="nome">
                {formatarDiaHora(l.terminada_em)} ({NOME_ESTADO[l.estado]})
              </span>
              <Fita liberado={l.bytes_liberados} lixeira={l.bytes_enviados_lixeira} />
              <span>Liberado de verdade: {formatarBytes(l.bytes_liberados)}</span>
              <span>Enviado para a Lixeira: {formatarBytes(l.bytes_enviados_lixeira)}</span>
              <span className="suave">
                {contar(l.itens_apagados, "apagado", "apagados")}, {contar(l.itens_pulados, "pulado", "pulados")},{" "}
                {contar(l.itens_com_erro, "com erro", "com erro")}
              </span>
              {l.itens_sem_lixeira > 0 ? (
                <span className="aviso-sem-lixeira">
                  Atenção: {contar(l.itens_sem_lixeira, "item foi apagado", "itens foram apagados")} sem passar pela
                  Lixeira.
                </span>
              ) : null}
            </li>
          ))}
        </ul>
      ) : null}
      {p.temMais ? (
        <p>
          <button type="button" className="botao" ref={mais}
            // aria-disabled em vez de disabled: o foco fica no botão enquanto carrega.
            aria-disabled={p.carregandoMais}
            onClick={() => (p.carregandoMais ? undefined : p.onCarregarMais())}
          >
            {p.carregandoMais ? "Carregando..." : "Carregar mais"}
          </button>
        </p>
      ) : null}
      <p>
        <button type="button" className="botao" onClick={p.onVoltar}>
          Voltar ao início
        </button>
      </p>
    </Colunas>
  );
}
