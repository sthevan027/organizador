// Tela 2.2: Analisando, e os estados de erro e de "nada para limpar".
import { useRef } from "react";
import { Mascote } from "../arte";
import type { CodigoErro, ProgressoAnalise } from "../contrato";
import { useResgatarFoco } from "../foco";
import { PARTES } from "../partes";
import { formatarBytes } from "../formato";
import { nomeDaEtapa, textoErro } from "../textos";
import { Barra, Caixa, Colunas, Etapas } from "./comum";

export interface AnalisandoProps {
  progresso: ProgressoAnalise | null;
  cancelando: boolean;
  /** O motor não aceitou o pedido de parar: a análise continua. */
  erroCancelar?: CodigoErro | null;
  onCancelar(): void;
}

export function Analisando({ progresso, cancelando, erroCancelar = null, onCancelar }: AnalisandoProps) {
  const parando = cancelando || progresso?.estado === "cancelando";
  const total = progresso?.itens_total ?? null;
  const atualAgora = progresso?.item_atual == null ? null : PARTES.indexOf(progresso.item_atual);
  // Entre um aviso e outro o motor pode não dizer a parte: fica na última.
  const ultima = useRef(-1);
  const h1 = useRef<HTMLHeadingElement>(null);
  useResgatarFoco(
    parando ? "parando" : erroCancelar ? "erro" : "analisando",
    () => h1.current?.closest("main")?.querySelector<HTMLElement>("[data-foco]") ?? h1.current,
  );
  if (atualAgora !== null && atualAgora >= 0) ultima.current = atualAgora;
  // Sem lista quando ela não bate com o motor: parte desconhecida ou outro total.
  const comLista = atualAgora !== -1 && (total === null || total === PARTES.length);
  return (
    <Colunas
      className={parando ? "em-analisando parando" : "em-analisando"}
      rotuladoPor="titulo-analisando"
      lado={
        <>
          <h1 id="titulo-analisando" tabIndex={-1} ref={h1}>
            {parando ? "Parando a análise..." : "Analisando o disco..."}
          </h1>
          <p className="suave">Só estamos olhando. Nada é apagado.</p>
          <Barra feitos={progresso?.itens_concluidos ?? 0} total={total} rotulo="Andamento da análise" />
          <div className="b-nums" aria-live="polite" role="status">
            <p>Agora: {parando ? "parando..." : nomeDaEtapa(progresso?.item_atual ?? null)}</p>
            {comLista && total !== null ? (
              <p className="suave">
                {progresso?.itens_concluidos} de {total} partes
              </p>
            ) : null}
            {progresso && progresso.bytes_encontrados > 0 ? (
              <p>Já achamos {formatarBytes(progresso.bytes_encontrados)} que dá para olhar.</p>
            ) : null}
          </div>
          {erroCancelar ? (
            <Caixa tipo="erro" papel="alert" foco>
              Não deu para parar a análise. Ela continua. {textoErro(erroCancelar)}
            </Caixa>
          ) : null}
        </>
      }
      pe={
        <button type="button" className="botao" onClick={onCancelar} disabled={parando}>
          {parando ? "Parando..." : "Cancelar"}
        </button>
      }
    >
      {comLista ? (
        <>
          <h2>Partes da análise</h2>
          <Etapas
            etapas={PARTES.map((c) => ({ chave: c, nome: nomeDaEtapa(c) }))}
            atual={total === null ? -1 : ultima.current}
            comMascote={!parando}
          />
        </>
      ) : null}
    </Colunas>
  );
}

export interface ErroTelaProps {
  titulo: string;
  codigo: CodigoErro | null;
  rotuloAcao: string;
  onAcao(): void;
  onInicio?: () => void;
}

export function ErroTela({ titulo, codigo, rotuloAcao, onAcao, onInicio }: ErroTelaProps) {
  return (
    <Colunas
      rotuladoPor="titulo-erro"
      lado={
        <>
          <h1 id="titulo-erro" tabIndex={-1}>
            {titulo}
          </h1>
          <Caixa tipo="erro" papel="alert">
            {textoErro(codigo)}
          </Caixa>
        </>
      }
      pe={
        <>
          <button type="button" className="botao primario" onClick={onAcao} autoFocus>
            {rotuloAcao}
          </button>
          {onInicio ? (
            <button type="button" className="botao" onClick={onInicio}>
              Voltar ao início
            </button>
          ) : null}
        </>
      }
    />
  );
}

export function AnaliseVazia({
  aviso,
  onAnalisar,
  onInicio,
}: {
  /** O que a análise deixou de procurar, quando deixou. */
  aviso?: string;
  onAnalisar(): void;
  onInicio(): void;
}) {
  return (
    <Colunas rotuladoPor="titulo-vazio">
      <div className="b-abre">
        <h1 id="titulo-vazio" tabIndex={-1}>
          Nada para limpar agora
        </h1>
        <p className="frase">
          Não achamos nada que valha a pena limpar.{aviso ? "" : " O seu disco está em ordem."}
        </p>
        {aviso ? <p className="suave">{aviso}</p> : null}
        <p className="acoes">
          <button type="button" className="botao primario" onClick={onAnalisar} autoFocus>
            Analisar de novo
          </button>
          <button type="button" className="botao" onClick={onInicio}>
            Voltar ao início
          </button>
        </p>
        <Mascote />
      </div>
    </Colunas>
  );
}
