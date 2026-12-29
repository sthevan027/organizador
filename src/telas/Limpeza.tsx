// Telas 2.5 (Limpando) e 2.6 (Resultado).
import { useEffect, useRef } from "react";
import { Mascote } from "../arte";
import type { CodigoErro, PreviaLimpeza, ProgressoLimpeza, ResultadoLimpeza } from "../contrato";
import type { ForaDaLimpeza } from "../controle";
import { useResgatarFoco } from "../foco";
import { contar, formatarBytes } from "../formato";
import { ITENS_COM_AJUDANTE, TEXTO_APAGADO_SEM_LIXEIRA, TEXTO_PASSO_COM_ADMIN, TEXTO_PULO, textoErro } from "../textos";
import { Barra, Caixa, Colunas, Etapas, Fita, Selo } from "./comum";
import { ReligarHibernacao, type EstadoReligar } from "./Hibernacao";

export interface LimpandoProps {
  progresso: ProgressoLimpeza | null;
  /** Nome do que está sendo limpo agora (a tela traduz o código). */
  nomeAtual: string | null;
  /** Já houve o primeiro clique em "Cancelar limpeza". */
  confirmandoCancelar: boolean;
  /** A pessoa confirmou que quer parar: mostra "parando" na hora, sem esperar o motor. */
  cancelando?: boolean;
  /** A prévia confirmada, para listar os itens. Sem ela, só a barra. */
  previa?: PreviaLimpeza | null;
  /** O motor não aceitou o pedido de parar: a limpeza continua. */
  erroCancelar?: CodigoErro | null;
  onCancelar(): void;
  onConfirmarCancelar(): void;
  onDesistirCancelar(): void;
}

export function Limpando(p: LimpandoProps) {
  const parando = p.cancelando === true || p.progresso?.estado === "cancelando";
  const passoComAdmin = p.progresso?.item_atual != null && ITENS_COM_AJUDANTE.includes(p.progresso.item_atual);
  const perguntando = !parando && p.confirmandoCancelar;
  const h1 = useRef<HTMLHeadingElement>(null);
  useResgatarFoco(
    parando ? "parando" : perguntando ? "pergunta" : p.erroCancelar ? "erro" : "limpando",
    () => h1.current?.closest("main")?.querySelector<HTMLElement>("[data-foco]") ?? h1.current,
  );
  const desistir = p.onDesistirCancelar;
  // Esc fecha a pergunta e a limpeza continua, esteja o foco onde estiver.
  useEffect(() => {
    if (!perguntando) return;
    const aoTeclar = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.preventDefault();
      desistir();
    };
    document.addEventListener("keydown", aoTeclar);
    return () => document.removeEventListener("keydown", aoTeclar);
  }, [perguntando, desistir]);
  const itens = (p.previa?.itens ?? []).filter((x) => x.sera_pulado === null);
  const total = p.progresso?.itens_total ?? null;
  const posicao = p.progresso?.item_atual == null ? null : itens.findIndex((x) => x.codigo === p.progresso?.item_atual);
  const ultima = useRef(-1);
  if (posicao !== null && posicao >= 0) ultima.current = posicao;
  // Sem a prévia (app reaberto no meio) ou se ela não bate com o motor: só a barra.
  const comLista = itens.length > 0 && posicao !== -1 && (total === null || total === itens.length);
  return (
    <Colunas
      className={parando ? "em-limpando parando" : "em-limpando"}
      rotuladoPor="titulo-limpando"
      lado={
        <>
          <h1 id="titulo-limpando" tabIndex={-1} ref={h1}>
            {parando ? "Parando a limpeza..." : "Limpando..."}
          </h1>
          <Barra feitos={p.progresso?.itens_concluidos ?? 0} total={total} rotulo="Andamento da limpeza" />
          <div className="b-nums" aria-live="polite" role="status">
            <p>Agora: {parando ? "parando..." : (p.nomeAtual ?? "preparando")}</p>
            {total !== null ? (
              <p className="suave">
                {p.progresso?.itens_concluidos} de {total} itens
              </p>
            ) : null}
            <p>Liberado até agora: {formatarBytes(p.progresso?.bytes_liberados ?? 0)}</p>
            <p>Enviado para a Lixeira até agora: {formatarBytes(p.progresso?.bytes_enviados_lixeira ?? 0)}</p>
          </div>
          {passoComAdmin ? (
            <Caixa tipo="info" papel="note">
              {TEXTO_PASSO_COM_ADMIN}
            </Caixa>
          ) : null}
          {p.erroCancelar && !parando ? (
            <Caixa tipo="erro" papel="alert" foco>
              Não deu para parar a limpeza. Ela continua. {textoErro(p.erroCancelar)}
            </Caixa>
          ) : null}
        </>
      }
      pe={
        parando ? (
          <button type="button" className="botao" disabled>
            Parando...
          </button>
        ) : perguntando ? (
          <Caixa tipo="atencao" papel="alert">
            O que já foi apagado não volta. Parar a limpeza agora?
            <span className="acoes">
              <button type="button" className="botao perigo" onClick={p.onConfirmarCancelar}>
                Sim, parar a limpeza
              </button>
              <button type="button" className="botao" onClick={p.onDesistirCancelar} autoFocus>
                Continuar limpando
              </button>
            </span>
          </Caixa>
        ) : (
          <button type="button" className="botao" onClick={p.onCancelar}>
            {passoComAdmin ? "Cancelar depois deste passo" : "Cancelar limpeza"}
          </button>
        )
      }
    >
      {comLista ? (
        <>
          <h2>Itens desta limpeza</h2>
          <Etapas
            etapas={itens.map((x) => ({
              chave: x.codigo,
              nome: x.nome,
              sub: `${formatarBytes(x.tamanho_bytes)}, ${x.destino === "lixeira" ? "tem volta" : "sem volta"}`,
              temVolta: x.destino === "lixeira",
            }))}
            atual={ultima.current}
            comMascote={!parando && !perguntando}
          />
        </>
      ) : null}
    </Colunas>
  );
}

export interface ResultadoProps {
  resultado: ResultadoLimpeza;
  /** Itens que a prévia já tinha avisado que seriam pulados. Não entram nas somas. */
  foraDaLimpeza?: readonly ForaDaLimpeza[];
  onAnalisarDeNovo(): void;
  onHistorico(): void;
  /** Só passa quando o app sabe religar; o botão aparece se a hibernação foi apagada, ou ficou sem confirmação, nesta limpeza. */
  religar?: { estado: EstadoReligar; onReligar(): void };
}

export function ResultadoTela({ resultado: r, foraDaLimpeza = [], onAnalisarDeNovo, onHistorico, religar }: ResultadoProps) {
  const cancelada = r.estado === "cancelada";
  const falhou = r.estado === "falhou";
  const codigosPulados = new Set(r.pulados.map((x) => x.codigo));
  // Com item sem confirmação, a tela não afirma que ele ficou onde estava.
  const semConfirmacao = r.pulados.filter((x) => x.motivo === "resultado_incerto");
  const incerto = semConfirmacao.length > 0;
  const bytesIncertos = semConfirmacao.reduce((s, x) => s + x.bytes_nao_apagados, 0);
  const bytesSemApagar = r.bytes_nao_apagados - bytesIncertos;
  const outrosPulados = r.pulados.filter((x) => x.motivo !== "resultado_incerto");
  const titulo = cancelada
    ? "Limpeza parada"
    : falhou
      ? "A limpeza não terminou"
      : incerto
        ? "Limpeza terminou sem confirmar tudo"
        : "Limpeza concluída";
  const desligouHibernacao = r.apagados.some((a) => a.codigo === "hibernacao");
  const hibernacaoIncerta = semConfirmacao.some((x) => x.codigo === "hibernacao");
  const semLixeira = r.apagados.filter((a) => a.sem_lixeira);
  const apagadosNormais = r.apagados.filter((a) => !a.sem_lixeira);

  return (
    <Colunas rotuladoPor="titulo-resultado">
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
        <p className="placar">
          <strong>Liberado de verdade: {formatarBytes(r.bytes_liberados)}</strong>
        </p>
        {bytesIncertos > 0 ? (
          <p>
            <strong>Sem confirmação: {formatarBytes(bytesIncertos)}</strong>
            <br />
            <span className="suave">Não sabemos se foi apagado.</span>
          </p>
        ) : null}
        <p>
          <strong>Enviado para a Lixeira: {formatarBytes(r.bytes_enviados_lixeira)}</strong>
          <br />
          <span className="suave">Isso ainda ocupa espaço até a Lixeira ser esvaziada.</span>
        </p>
        <p className="suave">
          Anunciado antes de começar: {formatarBytes(r.bytes_anunciados)}.
          {bytesSemApagar > 0 ? ` Ficou sem apagar: ${formatarBytes(bytesSemApagar)}.` : ""}
        </p>
      </div>

      {!cancelada && !falhou && !incerto ? <Mascote t={4} /> : null}
      <p className="acoes">
        <button type="button" className="botao primario" onClick={onAnalisarDeNovo} autoFocus>
          Analisar de novo
        </button>
        <button type="button" className="botao" onClick={onHistorico}>
          Ver histórico
        </button>
      </p>

      {/* Com item sem confirmação a fita pareceria uma barra concluída. */}
      {incerto ? null : <Fita liberado={r.bytes_liberados} lixeira={r.bytes_enviados_lixeira} />}

      <div className="colunas">
        <section>
          <h2>Apagados ({apagadosNormais.length})</h2>
          {apagadosNormais.length === 0 ? (
            <p>{incerto ? "Nenhuma exclusão foi confirmada." : "Nada foi apagado."}</p>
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

          {religar && (desligouHibernacao || hibernacaoIncerta) ? (
            <>
              <h2>Hibernação</h2>
              <p>
                {desligouHibernacao
                  ? "A hibernação e a inicialização rápida ficaram desligadas."
                  : "Não deu para confirmar se a hibernação foi desligada. Se quiser garantir que ela continue ligada, religue."}
              </p>
              <ReligarHibernacao estado={religar.estado} onReligar={religar.onReligar} />
            </>
          ) : null}
        </section>
        <section>
          {incerto ? (
            <>
              <h2>Sem confirmação ({semConfirmacao.length})</h2>
              <ul className="lista-previa">
                {semConfirmacao.map((x, n) => (
                  <li key={`${x.codigo}-${n}`}>
                    <span className="nome">{x.nome}</span>
                    <span className="suave">{TEXTO_PULO[x.motivo]}</span>
                  </li>
                ))}
              </ul>
            </>
          ) : null}

          {outrosPulados.length > 0 ? (
            <>
              <h2>Pulados ({outrosPulados.length})</h2>
              <ul className="lista-previa">
                {outrosPulados.map((x, n) => (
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
        </section>
      </div>
    </Colunas>
  );
}
