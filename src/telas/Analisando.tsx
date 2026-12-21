// Tela 2.2: Analisando, e os estados de erro e de "nada para limpar".
import type { CodigoErro, ProgressoAnalise } from "../contrato";
import { formatarBytes } from "../formato";
import { nomeDaEtapa, textoErro } from "../textos";
import { Barra, Caixa } from "./comum";

export interface AnalisandoProps {
  progresso: ProgressoAnalise | null;
  cancelando: boolean;
  /** O motor não aceitou o pedido de parar: a análise continua. */
  erroCancelar?: CodigoErro | null;
  onCancelar(): void;
}

export function Analisando({ progresso, cancelando, erroCancelar = null, onCancelar }: AnalisandoProps) {
  const parando = cancelando || progresso?.estado === "cancelando";
  return (
    <section aria-labelledby="titulo-analisando" className="tela">
      <h1 id="titulo-analisando" tabIndex={-1}>
        {parando ? "Parando a análise..." : "Analisando o disco..."}
      </h1>
      <p className="suave">Só estamos olhando. Nada é apagado.</p>
      <Barra
        feitos={progresso?.itens_concluidos ?? 0}
        total={progresso?.itens_total ?? null}
        rotulo="Andamento da análise"
      />
      <div aria-live="polite" role="status">
        <p>Agora: {parando ? "parando..." : nomeDaEtapa(progresso?.item_atual ?? null)}</p>
        {progresso && progresso.bytes_encontrados > 0 ? (
          <p>Já achamos {formatarBytes(progresso.bytes_encontrados)} que dá para olhar.</p>
        ) : null}
      </div>
      {erroCancelar ? (
        <Caixa tipo="erro" papel="alert">
          Não deu para parar a análise. Ela continua. {textoErro(erroCancelar)}
        </Caixa>
      ) : null}
      <p>
        <button type="button" onClick={onCancelar} disabled={parando}>
          {parando ? "Parando..." : "Cancelar"}
        </button>
      </p>
    </section>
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
    <section aria-labelledby="titulo-erro" className="tela">
      <h1 id="titulo-erro" tabIndex={-1}>
        {titulo}
      </h1>
      <Caixa tipo="erro" papel="alert">
        {textoErro(codigo)}
      </Caixa>
      <p className="acoes">
        <button type="button" className="primario" onClick={onAcao} autoFocus>
          {rotuloAcao}
        </button>
        {onInicio ? (
          <button type="button" onClick={onInicio}>
            Voltar ao início
          </button>
        ) : null}
      </p>
    </section>
  );
}

export function AnaliseVazia({ onAnalisar, onInicio }: { onAnalisar(): void; onInicio(): void }) {
  return (
    <section aria-labelledby="titulo-vazio" className="tela">
      <h1 id="titulo-vazio" tabIndex={-1}>
        Nada para limpar agora
      </h1>
      <p>Não achamos nada que valha a pena limpar. O seu disco está em ordem.</p>
      <p className="acoes">
        <button type="button" className="primario" onClick={onAnalisar} autoFocus>
          Analisar de novo
        </button>
        <button type="button" onClick={onInicio}>
          Voltar ao início
        </button>
      </p>
    </section>
  );
}
