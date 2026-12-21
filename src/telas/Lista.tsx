// Tela 2.3: resultado da análise, em três grupos.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  analiseExpirou,
  type Analise,
  type CodigoErro,
  type CodigoItem,
  type Grupo,
  type Item,
  type SubItem,
} from "../contrato";
import { contar, formatarBytes, formatarBytesFalado, formatarDiaHora, minutosRestantes } from "../formato";
import {
  itensDoGrupo,
  marcadosDoItem,
  podeMarcar,
  proximoIndice,
  totaisMarcados,
  type Marcados,
} from "../selecao";
import {
  AVISO_POR_CODIGO,
  DESCRICAO_GRUPO,
  ORDEM_GRUPOS,
  TEXTO_BLOQUEIO,
  TEXTO_DESTINO,
  TEXTO_MOTIVO_LISTAGEM,
  TITULO_GRUPO,
  textoErro,
  textoUltimoUso,
} from "../textos";
import { Caixa, Selo } from "./comum";

export interface ListaProps {
  analise: Analise;
  marcados: Marcados;
  agora: Date;
  verificando: ReadonlySet<CodigoItem>;
  erro: CodigoErro | null;
  /** Só para testes e imagens: sub-itens já abertos. */
  abertosInicial?: readonly string[];
  onAlternar(codigo: CodigoItem): void;
  onMarcarSeguro(): void;
  onVerificar(codigo: CodigoItem): void;
  onAbrirDesinstalar(codigo: CodigoItem): void;
  onLimpar(): void;
  onAnalisarDeNovo(): void;
}

/**
 * O resumo fica colado no pé da janela e, sem isto, cobriria o item que recebe o foco do teclado.
 * Em vez de um número fixo (o rodapé quebra de linha e muda de altura), medimos o rodapé de verdade
 * e dizemos ao navegador quanto da área de baixo não vale para rolagem (`scroll-padding-bottom`).
 * Se o rodapé ficar grande demais para a janela (zoom alto), ele deixa de grudar e rola junto.
 */
function useReservaDoRodape() {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const raiz = document.documentElement;
    const medir = () => {
      const altura = el.getBoundingClientRect().height;
      const solto = altura > window.innerHeight * 0.4;
      el.classList.toggle("solto", solto);
      raiz.style.setProperty("--reserva-rodape", solto ? "0px" : `${Math.ceil(altura) + 16}px`);
    };
    medir();
    const obs = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(medir);
    obs?.observe(el);
    window.addEventListener("resize", medir);
    return () => {
      obs?.disconnect();
      window.removeEventListener("resize", medir);
      raiz.style.removeProperty("--reserva-rodape");
    };
  }, []);
  return ref;
}

function tamanhoTexto(bytes: number, estimado: boolean): string {
  return estimado ? `cerca de ${formatarBytes(bytes)}` : formatarBytes(bytes);
}

export function Lista(p: ListaProps) {
  // Grupos abertos e detalhes abertos ficam só na tela, não no motor.
  const [gruposFechados, setGruposFechados] = useState<ReadonlySet<string>>(new Set());
  const [abertos, setAbertos] = useState<ReadonlySet<string>>(new Set(p.abertosInicial ?? []));

  const rodape = useReservaDoRodape();
  const expirada = analiseExpirou(p.analise, p.agora);
  const totais = totaisMarcados(p.analise, p.marcados);
  const nada = totais.quantidade === 0;

  const mudar = (conjunto: ReadonlySet<string>, id: string, aberto: boolean) => {
    const novo = new Set(conjunto);
    if (aberto) novo.add(id);
    else novo.delete(id);
    return novo;
  };

  function aoTeclar(e: KeyboardEvent<HTMLElement>) {
    const alvo = e.target as HTMLElement;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault();
      p.onMarcarSeguro();
      return;
    }
    if (["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key) && alvo.matches("[data-nav]")) {
      const navegaveis = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("[data-nav]")).filter(
        (x) => !(x as HTMLButtonElement).disabled,
      );
      const proximo = navegaveis[proximoIndice(navegaveis.length, navegaveis.indexOf(alvo), e.key)];
      if (proximo) {
        e.preventDefault();
        proximo.focus();
      }
      return;
    }
    if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && alvo.dataset.alternavel) {
      e.preventDefault();
      const abrir = e.key === "ArrowRight";
      const id = alvo.dataset.alternavel;
      if (alvo.dataset.tipo === "grupo") setGruposFechados((c) => mudar(c, id, !abrir));
      else setAbertos((c) => mudar(c, id, abrir));
      return;
    }
    const linha = alvo.closest<HTMLElement>("[data-linha]");
    if (e.key === "Enter" && alvo.matches('input[type="checkbox"]')) {
      const botao = linha?.querySelector<HTMLButtonElement>("[data-detalhes]");
      if (botao) {
        e.preventDefault();
        botao.click();
      }
    }
    if (e.key === "Escape" && linha) {
      const botao = linha.querySelector<HTMLButtonElement>("[data-detalhes]");
      if (botao?.getAttribute("aria-expanded") === "true") {
        e.preventDefault();
        botao.click();
        linha.querySelector<HTMLElement>("[data-nav]")?.focus();
      }
    }
  }

  return (
    <section aria-labelledby="titulo-lista" className="tela lista" onKeyDown={aoTeclar}>
      <h1 id="titulo-lista" tabIndex={-1}>
        O que dá para limpar
      </h1>
      <p className="suave">
        Análise de {formatarDiaHora(p.analise.criada_em)}.{" "}
        {expirada
          ? "Ela já ficou velha."
          : `Vale por mais ${contar(minutosRestantes(p.analise.valida_ate, p.agora), "minuto", "minutos")}.`}
      </p>
      <p className="suave">
        Teclado: Tab e as setas andam pela lista, Espaço marca, Enter abre os detalhes e Ctrl+A marca só o
        grupo Seguro.
      </p>

      {expirada ? (
        <Caixa tipo="atencao" papel="alert" titulo="Análise velha.">
          O disco pode ter mudado desde então. Analise de novo antes de limpar.{" "}
          <button type="button" onClick={p.onAnalisarDeNovo}>
            Analisar de novo
          </button>
        </Caixa>
      ) : null}
      {p.erro ? (
        <Caixa tipo="erro" papel="alert">
          {textoErro(p.erro)}
        </Caixa>
      ) : null}

      {ORDEM_GRUPOS.map((grupo) => (
        <GrupoLista
          key={grupo}
          grupo={grupo}
          itens={itensDoGrupo(p.analise, grupo)}
          aberto={!gruposFechados.has(grupo)}
          abertos={abertos}
          propsLista={p}
          onAlternarGrupo={(aberto) => setGruposFechados((c) => mudar(c, grupo, !aberto))}
          onAlternarSub={(id, aberto) => setAbertos((c) => mudar(c, id, aberto))}
        />
      ))}

      <div ref={rodape} className="rodape" role="region" aria-label="Resumo do que está marcado" aria-live="polite">
        <div className="resumo">
          <strong>{nada ? "Nada marcado" : contar(totais.quantidade, "item marcado", "itens marcados")}</strong>
          <span>
            Libera até{" "}
            <b aria-label={formatarBytesFalado(totais.definitivo)}>{formatarBytes(totais.definitivo)}</b> de
            verdade
          </span>
          <span>
            Vai para a Lixeira: <b aria-label={formatarBytesFalado(totais.lixeira)}>{formatarBytes(totais.lixeira)}</b>{" "}
            (só libera espaço quando a Lixeira for esvaziada)
          </span>
          {totais.algumEstimado ? <span>Alguns tamanhos são estimados.</span> : null}
        </div>
        <button type="button" className="primario grande" disabled={nada || expirada} onClick={p.onLimpar}>
          Limpar selecionados
        </button>
      </div>
    </section>
  );
}

interface GrupoProps {
  grupo: Grupo;
  itens: Item[];
  aberto: boolean;
  abertos: ReadonlySet<string>;
  propsLista: ListaProps;
  onAlternarGrupo(aberto: boolean): void;
  onAlternarSub(id: string, aberto: boolean): void;
}

function GrupoLista({ grupo, itens, aberto, abertos, propsLista, onAlternarGrupo, onAlternarSub }: GrupoProps) {
  const idGrupo = `grupo-${grupo}`;
  if (itens.length === 0) return null;
  return (
    <div className={`grupo grupo-${grupo}`}>
      <h2>
        <button
          type="button"
          className="cabeca-grupo"
          data-nav
          data-alternavel={grupo}
          data-tipo="grupo"
          aria-expanded={aberto}
          aria-controls={idGrupo}
          onClick={() => onAlternarGrupo(!aberto)}
        >
          {TITULO_GRUPO[grupo]} ({itens.length})
        </button>
      </h2>
      <p className="suave">{DESCRICAO_GRUPO[grupo]}</p>
      {aberto ? (
        <ul id={idGrupo} className="itens">
          {itens.map((item) => (
            <LinhaItem
              key={item.codigo}
              item={item}
              abertos={abertos}
              p={propsLista}
              onAlternarSub={onAlternarSub}
            />
          ))}
        </ul>
      ) : null}
    </div>
  );
}

function Selos({ item }: { item: Item }) {
  if (item.destino === null) return null;
  const d = TEXTO_DESTINO[item.destino];
  return (
    <>
      <Selo tipo={item.destino === "definitivo" ? "sem-volta" : "tem-volta"}>{d.selo}</Selo>
      {item.tamanho_estimado ? <Selo tipo="estimado">estimado</Selo> : null}
      {item.precisa_admin ? <Selo tipo="admin">pede permissão do Windows</Selo> : null}
    </>
  );
}

function LinhaItem({
  item,
  abertos,
  p,
  onAlternarSub,
}: {
  item: Item;
  abertos: ReadonlySet<string>;
  p: ListaProps;
  onAlternarSub(id: string, aberto: boolean): void;
}) {
  const [detalhes, setDetalhes] = useState(false);
  const idCheck = `marca-${item.codigo}`;
  const temSubs = item.sub_itens.length > 0;
  const soSaber = item.grupo === "so_para_saber";
  const marcavel = podeMarcar(p.analise, item.codigo);
  const bloqueado = item.bloqueio !== null;
  const subAberto = abertos.has(item.codigo);
  const verificando = p.verificando.has(item.codigo);
  const aviso = AVISO_POR_CODIGO[item.codigo];
  const mostrarArquivos = !soSaber && item.quantidade_arquivos > 0;

  return (
    <li className={`item${bloqueado ? " bloqueado" : ""}`} data-linha data-item={item.codigo}>
      <div className="linha">
        {soSaber || temSubs ? null : (
          <input
            id={idCheck}
            type="checkbox"
            data-nav
            checked={p.marcados.has(item.codigo)}
            disabled={!marcavel}
            onChange={() => p.onAlternar(item.codigo)}
            aria-describedby={`desc-${item.codigo}`}
          />
        )}
        {soSaber || temSubs ? (
          <span className="nome">{item.nome}</span>
        ) : (
          <label htmlFor={idCheck} className="nome">
            {item.nome}
          </label>
        )}
        <span className="tamanho">{tamanhoTexto(item.tamanho_bytes, item.tamanho_estimado)}</span>
        <button
          type="button"
          className="link"
          data-detalhes
          aria-expanded={detalhes}
          aria-controls={`det-${item.codigo}`}
          onClick={() => setDetalhes((d) => !d)}
        >
          {detalhes ? "Fechar detalhes" : "Detalhes"}
        </button>
      </div>
      <div className="selos" id={`desc-${item.codigo}`}>
        <Selos item={item} />
        {mostrarArquivos ? <span className="suave">{contar(item.quantidade_arquivos, "arquivo", "arquivos")}</span> : null}
        {temSubs ? (
          <span className="suave">
            {marcadosDoItem(p.analise, item, p.marcados)} de {item.sub_itens.length} marcados
          </span>
        ) : null}
      </div>

      {bloqueado ? (
        <div className="bloqueio">
          <span>{TEXTO_BLOQUEIO[item.bloqueio!.codigo]}</span>{" "}
          {item.bloqueio!.codigo === "navegador_aberto" || item.bloqueio!.codigo === "programa_em_uso" ? (
            <button type="button" data-nav disabled={verificando} onClick={() => p.onVerificar(item.codigo)}>
              {verificando ? "Verificando..." : "Já fechei, verificar de novo"}
            </button>
          ) : null}
        </div>
      ) : null}

      {detalhes ? (
        <div id={`det-${item.codigo}`} className="detalhes">
          <p>{item.explicacao}</p>
          {item.motivo_listagem && !temSubs ? <p>{TEXTO_MOTIVO_LISTAGEM[item.motivo_listagem]}</p> : null}
          {item.destino ? <p>{TEXTO_DESTINO[item.destino].longo}</p> : null}
          {aviso ? <p className="aviso-item">{aviso}</p> : null}
          {soSaber ? <p>{textoUltimoUso(item)}</p> : null}
        </div>
      ) : null}

      {soSaber && item.acao === "abrir_desinstalar" ? (
        <button type="button" data-nav onClick={() => p.onAbrirDesinstalar(item.codigo)}>
          Abrir desinstalar do Windows
        </button>
      ) : null}

      {temSubs ? (
        <>
          <button
            type="button"
            className="link"
            data-nav
            data-alternavel={item.codigo}
            data-tipo="sub"
            aria-expanded={subAberto}
            aria-controls={`subs-${item.codigo}`}
            onClick={() => onAlternarSub(item.codigo, !subAberto)}
          >
            {subAberto ? "Esconder a lista" : "Escolher um a um"} ({item.sub_itens.length})
          </button>
          {subAberto ? (
            <ul id={`subs-${item.codigo}`} className="subitens">
              {item.sub_itens.map((s) => (
                <LinhaSub key={s.codigo} sub={s} item={item} p={p} />
              ))}
            </ul>
          ) : null}
          {item.motivo_listagem ? <p className="suave">{TEXTO_MOTIVO_LISTAGEM[item.motivo_listagem]}</p> : null}
        </>
      ) : null}
    </li>
  );
}

function LinhaSub({ sub, item, p }: { sub: SubItem; item: Item; p: ListaProps }) {
  const idCheck = `marca-${sub.codigo}`;
  const marcavel = podeMarcar(p.analise, sub.codigo);
  return (
    <li className="sub" data-linha>
      <div className="linha">
        <input
          id={idCheck}
          type="checkbox"
          data-nav
          checked={p.marcados.has(sub.codigo)}
          disabled={!marcavel}
          onChange={() => p.onAlternar(sub.codigo)}
        />
        <label htmlFor={idCheck} className="nome">
          {sub.nome}
        </label>
        <span className="tamanho">{tamanhoTexto(sub.tamanho_bytes, sub.tamanho_estimado)}</span>
      </div>
      <div className="selos">
        {item.destino ? (
          <Selo tipo={item.destino === "definitivo" ? "sem-volta" : "tem-volta"}>{TEXTO_DESTINO[item.destino].selo}</Selo>
        ) : null}
        {sub.quantidade_arquivos > 0 ? (
          <span className="suave">{contar(sub.quantidade_arquivos, "arquivo", "arquivos")}</span>
        ) : null}
        {sub.caminho_exibicao ? <span className="suave caminho">{sub.caminho_exibicao}</span> : null}
        {item.motivo_listagem === "programa_nao_encontrado" ? (
          <span className="suave">{TEXTO_MOTIVO_LISTAGEM.programa_nao_encontrado}</span>
        ) : null}
      </div>
    </li>
  );
}
