// Telas 2.5 (Limpando) e 2.6 (Resultado).
import type { CodigoErro, ProgressoLimpeza, ResultadoLimpeza } from "../contrato";
import type { ForaDaLimpeza } from "../controle";
import { contar, formatarBytes } from "../formato";
import { ITENS_COM_AJUDANTE, TEXTO_APAGADO_SEM_LIXEIRA, TEXTO_PASSO_COM_ADMIN, TEXTO_PULO, textoErro } from "../textos";
import { Barra, Caixa, Selo } from "./comum";
import { ReligarHibernacao, type EstadoReligar } from "./Hibernacao";

export interface LimpandoProps {
  progresso: ProgressoLimpeza | null;
  /** Nome do que está sendo limpo agora (a tela traduz o código). */
  nomeAtual: string | null;
  /** Já houve o primeiro clique em "Cancelar limpeza". */
  confirmandoCancelar: boolean;
  /** A pessoa confirmou que quer parar: mostra "parando" na hora, sem esperar o motor. */
  cancelando?: boolean;
  /** O motor não aceitou o pedido de parar: a limpeza continua. */
  erroCancelar?: CodigoErro | null;
  onCancelar(): void;
  onConfirmarCancelar(): void;
  onDesistirCancelar(): void;
}

export function Limpando(p: LimpandoProps) {
  const parando = p.cancelando === true || p.progresso?.estado === "cancelando";
  const passoComAdmin = p.progresso?.item_atual != null && ITENS_COM_AJUDANTE.includes(p.progresso.item_atual);
  return (
    <section aria-labelledby="titulo-limpando" className="tela">
      <h1 id="titulo-limpando" tabIndex={-1}>
        {parando ? "Parando a limpeza..." : "Limpando..."}
      </h1>
      <Barra
        feitos={p.progresso?.itens_concluidos ?? 0}
        total={p.progresso?.itens_total ?? null}
        rotulo="Andamento da limpeza"
      />
      <div aria-live="polite" role="status">
        <p>Agora: {parando ? "parando..." : (p.nomeAtual ?? "preparando")}</p>
        <p>Liberado até agora: {formatarBytes(p.progresso?.bytes_liberados ?? 0)}</p>
        <p>Enviado para a Lixeira até agora: {formatarBytes(p.progresso?.bytes_enviados_lixeira ?? 0)}</p>
      </div>
      {passoComAdmin ? (
        <Caixa tipo="info" papel="note">
          {TEXTO_PASSO_COM_ADMIN}
        </Caixa>
      ) : null}
      {p.erroCancelar && !parando ? (
        <Caixa tipo="erro" papel="alert">
          Não deu para parar a limpeza. Ela continua. {textoErro(p.erroCancelar)}
        </Caixa>
      ) : null}
      {parando ? null : p.confirmandoCancelar ? (
        <Caixa tipo="atencao" papel="alert">
          O que já foi apagado não volta. Parar a limpeza agora?{" "}
          <button type="button" className="perigo" onClick={p.onConfirmarCancelar} autoFocus>
            Sim, parar a limpeza
          </button>{" "}
          <button type="button" onClick={p.onDesistirCancelar}>
            Continuar limpando
          </button>
        </Caixa>
      ) : (
        <p>
          <button type="button" onClick={p.onCancelar}>
            {passoComAdmin ? "Cancelar depois deste passo" : "Cancelar limpeza"}
          </button>
        </p>
      )}
    </section>
  );
}

export interface ResultadoProps {
  resultado: ResultadoLimpeza;
  /** Itens que a prévia já tinha avisado que seriam pulados. Não entram nas somas. */
  foraDaLimpeza?: readonly ForaDaLimpeza[];
  onAnalisarDeNovo(): void;
  onHistorico(): void;
  /** Só passa quando o app sabe religar; o botão aparece se a hibernação foi apagada nesta limpeza. */
  religar?: { estado: EstadoReligar; onReligar(): void };
}

export function ResultadoTela({ resultado: r, foraDaLimpeza = [], onAnalisarDeNovo, onHistorico, religar }: ResultadoProps) {
  const cancelada = r.estado === "cancelada";
  const falhou = r.estado === "falhou";
  const codigosPulados = new Set(r.pulados.map((x) => x.codigo));
  const titulo = cancelada ? "Limpeza parada" : falhou ? "A limpeza não terminou" : "Limpeza concluída";
  const diferenca = r.bytes_nao_apagados > 0;
  const semLixeira = r.apagados.filter((a) => a.sem_lixeira);
  const apagadosNormais = r.apagados.filter((a) => !a.sem_lixeira);

  return (
    <section aria-labelledby="titulo-resultado" className="tela">
      <h1 id="titulo-resultado" tabIndex={-1}>
        {titulo}
      </h1>
      {cancelada ? (
        <Caixa tipo="info">
          Limpeza parada. Já apagamos {contar(r.apagados.length, "item", "itens")} (
          {formatarBytes(r.bytes_liberados)} liberados de verdade).
          {r.pulados.length + r.erros.length > 0
            ? " O que ficou sem apagar, inteiro ou em parte, está nas listas abaixo."
            : " Nada mais foi tocado."}
        </Caixa>
      ) : null}

      <div className="totais" role="group" aria-label="Totais">
        <p>
          <strong>Liberado de verdade: {formatarBytes(r.bytes_liberados)}</strong>
        </p>
        <p>
          <strong>Enviado para a Lixeira: {formatarBytes(r.bytes_enviados_lixeira)}</strong>
          <br />
          <span className="suave">Isso ainda ocupa espaço até a Lixeira ser esvaziada.</span>
        </p>
        <p className="suave">
          Anunciado antes de começar: {formatarBytes(r.bytes_anunciados)}.
          {diferenca ? ` Ficou sem apagar: ${formatarBytes(r.bytes_nao_apagados)}.` : ""}
        </p>
      </div>

      <h2>Apagados ({apagadosNormais.length})</h2>
      {apagadosNormais.length === 0 ? (
        <p>Nada foi apagado.</p>
      ) : (
        <ul className="lista-previa">
          {apagadosNormais.map((a, n) => (
            <li key={`${a.codigo}-${n}`}>
              <span className="nome">{a.nome}</span>
              <span className="tamanho">
                {formatarBytes(a.destino === "lixeira" ? a.bytes_enviados_lixeira : a.bytes_liberados)}
              </span>
              <Selo tipo={a.destino === "definitivo" ? "sem-volta" : "tem-volta"}>
                {a.destino === "definitivo" ? "apagado de vez" : "foi para a Lixeira"}
              </Selo>
              {codigosPulados.has(a.codigo) ? <Selo tipo="neutro">limpo em parte</Selo> : null}
            </li>
          ))}
        </ul>
      )}

      {semLixeira.length > 0 ? (
        <>
          <h2>Apagados sem passar pela Lixeira ({semLixeira.length})</h2>
          <Caixa tipo="atencao">{TEXTO_APAGADO_SEM_LIXEIRA}</Caixa>
          <ul className="lista-previa">
            {semLixeira.map((a, n) => (
              <li key={`${a.codigo}-sl-${n}`}>
                <span className="nome">{a.nome}</span>
                <span className="tamanho">{formatarBytes(a.bytes_liberados)}</span>
                <Selo tipo="sem-volta">sem volta pela Lixeira</Selo>
              </li>
            ))}
          </ul>
        </>
      ) : null}

      {religar && r.apagados.some((a) => a.codigo === "hibernacao") ? (
        <>
          <h2>Hibernação</h2>
          <p>A hibernação e a inicialização rápida ficaram desligadas.</p>
          <ReligarHibernacao estado={religar.estado} onReligar={religar.onReligar} />
        </>
      ) : null}

      {r.pulados.length > 0 ? (
        <>
          <h2>Pulados ({r.pulados.length})</h2>
          <ul className="lista-previa">
            {r.pulados.map((x, n) => (
              <li key={`${x.codigo}-${n}`}>
                <span className="nome">{x.nome}</span>
                <span className="suave">{TEXTO_PULO[x.motivo]}</span>
                <span className="tamanho">ficou {formatarBytes(x.bytes_nao_apagados)}</span>
              </li>
            ))}
          </ul>
        </>
      ) : null}

      {foraDaLimpeza.length > 0 ? (
        <>
          <h2>Ficaram de fora ({foraDaLimpeza.length})</h2>
          <p className="suave">Já tinham sido avisados antes de limpar. Não entram em nenhum total acima.</p>
          <ul className="lista-previa">
            {foraDaLimpeza.map((x) => (
              <li key={x.codigo}>
                <span className="nome">{x.nome}</span>
                <span className="suave">{TEXTO_PULO[x.motivo]}</span>
              </li>
            ))}
          </ul>
        </>
      ) : null}

      {r.erros.length > 0 ? (
        <>
          <h2>Com erro ({r.erros.length})</h2>
          <ul className="lista-previa">
            {r.erros.map((x, n) => (
              <li key={`${x.codigo}-${n}`}>
                <span className="nome">{x.nome}</span>
                <span>{textoErro(x.erro)}</span>
                <span className="tamanho">ficou {formatarBytes(x.bytes_nao_apagados)}</span>
              </li>
            ))}
          </ul>
        </>
      ) : null}

      <p className="acoes">
        <button type="button" className="primario" onClick={onAnalisarDeNovo} autoFocus>
          Analisar de novo
        </button>
        <button type="button" onClick={onHistorico}>
          Ver histórico
        </button>
      </p>
    </section>
  );
}
