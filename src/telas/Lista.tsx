// Tela 2.3: resultado da análise, em três grupos.
import { useEffect, useState, type KeyboardEvent, type PointerEvent } from "react";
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
  soAviso,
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
import { Icone } from "../arte";
import { Mapa, type Folha } from "../Mapa";
import { Caixa, Colunas } from "./comum";

export interface ListaProps {
  analise: Analise;
  marcados: Marcados;
  agora: Date;
  verificando: ReadonlySet<CodigoItem>;
  erro: CodigoErro | null;
  /** Só para testes e imagens: sub-itens já abertos. */
  abertosInicial?: readonly string[];
  /** Só para testes e imagens: grupo mostrado ao abrir. */
  grupoInicial?: Grupo;
  onAlternar(codigo: CodigoItem): void;
  onMarcarSeguro(): void;
  onVerificar(codigo: CodigoItem): void;
  onAbrirDesinstalar(codigo: CodigoItem): void;
  onLimpar(): void;
  onAnalisarDeNovo(): void;
}

function tamanhoTexto(bytes: number, estimado: boolean): string {
  return estimado ? `cerca de ${formatarBytes(bytes)}` : formatarBytes(bytes);
}

export function Lista(p: ListaProps) {
  // Grupo escolhido e detalhes abertos ficam só na tela, não no motor.
  const [escolhido, setEscolhido] = useState<Grupo | null>(p.grupoInicial ?? null);
  const [abertos, setAbertos] = useState<ReadonlySet<string>>(new Set(p.abertosInicial ?? []));
  const [teclado, setTeclado] = useState(false);
  const [alvo, setAlvo] = useState<readonly string[]>([]);
  const [focar, setFocar] = useState<CodigoItem | null>(null);

  const expirada = analiseExpirou(p.analise, p.agora);
  const totais = totaisMarcados(p.analise, p.marcados);
  const nada = totais.quantidade === 0;
  const comItens = ORDEM_GRUPOS.filter((g) => itensDoGrupo(p.analise, g).length > 0);
  const grupo = escolhido && comItens.includes(escolhido) ? escolhido : (comItens[0] ?? "seguro");
  const itens = itensDoGrupo(p.analise, grupo).sort((a, b) => Number(soAviso(b)) - Number(soAviso(a)));
  const saber = grupo === "so_para_saber";

  const mudar = (id: string, aberto: boolean) =>
    setAbertos((conjunto) => {
      const novo = new Set(conjunto);
      if (aberto) novo.add(id);
      else novo.delete(id);
      return novo;
    });

  const folhas: Folha[] = itens.filter((i) => !soAviso(i)).flatMap((item) =>
    (item.sub_itens.length > 0 ? item.sub_itens : [item]).map((x) => ({
      codigo: x.codigo,
      nome: x === item ? item.nome : `${item.nome}: ${x.nome}`,
      bytes: x.tamanho_bytes,
      marcado: p.marcados.has(x.codigo),
      lixeira: item.destino === "lixeira",
    })),
  );

  // Clique num bloco: abre a lista de dentro, se preciso, e leva o foco até a linha.
  useEffect(() => {
    if (focar === null) return;
    const linha = Array.from(document.querySelectorAll<HTMLElement>("li[data-item]")).find(
      (x) => x.dataset.item === focar,
    );
    const controle = linha?.querySelector<HTMLElement>("[data-nav]:not(:disabled), [data-detalhes]");
    controle?.focus({ preventScroll: true });
    linha?.scrollIntoView({ block: "center" });
    setFocar(null);
  }, [focar]);

  function escolherBloco(codigo: CodigoItem) {
    const pai = itens.find((i) => i.sub_itens.some((s) => s.codigo === codigo));
    if (pai) mudar(pai.codigo, true);
    setFocar(codigo);
  }

  /** Passar o mouse numa linha acende os blocos dela no mapa. */
  function aoApontar(e: PointerEvent<HTMLElement>) {
    const codigo = (e.target as HTMLElement).closest<HTMLElement>("li[data-item]")?.dataset.item;
    if (!codigo) return;
    const item = itens.find((i) => i.codigo === codigo);
    setAlvo(item && item.sub_itens.length > 0 ? item.sub_itens.map((s) => s.codigo) : [codigo]);
  }

  function aoTeclar(e: KeyboardEvent<HTMLElement>) {
    const tecla = e.target as HTMLElement;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") {
      e.preventDefault();
      p.onMarcarSeguro();
      return;
    }
    if (["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key) && tecla.matches("[data-nav]")) {
      const navegaveis = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("[data-nav]")).filter(
        (x) => !(x as HTMLButtonElement).disabled,
      );
      const proximo = navegaveis[proximoIndice(navegaveis.length, navegaveis.indexOf(tecla), e.key)];
      if (proximo) {
        e.preventDefault();
        proximo.focus();
      }
      return;
    }
    if ((e.key === "ArrowLeft" || e.key === "ArrowRight") && tecla.dataset.alternavel) {
      e.preventDefault();
      mudar(tecla.dataset.alternavel, e.key === "ArrowRight");
      return;
    }
    const linha = tecla.closest<HTMLElement>("[data-linha]");
    if (e.key === "Enter" && tecla.matches('input[type="checkbox"]')) {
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
    <Colunas
      className="lista"
      rotuladoPor="titulo-lista"
      onKeyDown={aoTeclar}
      lado={
        <div className="b-grupos" role="group" aria-label="Grupos">
          {comItens.map((g) => {
            const doGrupo = itensDoGrupo(p.analise, g).filter((i) => !soAviso(i));
            const comMarca = doGrupo.filter((i) =>
              i.sub_itens.length > 0 ? marcadosDoItem(p.analise, i, p.marcados) > 0 : p.marcados.has(i.codigo),
            ).length;
            return (
              <button
                key={g}
                type="button"
                className="b-grupo"
                data-nav
                aria-pressed={g === grupo}
                onClick={() => {
                  setEscolhido(g);
                  setAlvo([]);
                }}
              >
                <span className="b-quad" aria-hidden="true" />
                <span className="b-gtxt">
                  <span className="b-gtop">
                    <span>{TITULO_GRUPO[g]}</span>
                    {doGrupo.length ? (
                      <span className="num">{formatarBytes(doGrupo.reduce((t, i) => t + i.tamanho_bytes, 0))}</span>
                    ) : null}
                  </span>
                  {doGrupo.length ? (
                    <span className="b-gcont">
                      {contar(doGrupo.length, "item", "itens")}
                      {g === "so_para_saber"
                        ? ""
                        : `, ${comMarca ? contar(comMarca, "marcado", "marcados") : "nada marcado"}`}
                    </span>
                  ) : null}
                </span>
              </button>
            );
          })}
        </div>
      }
      pe={
        <div className="b-resumo" role="region" aria-label="Resumo do que está marcado" aria-live="polite">
          <div className="resumo">
            <strong>{nada ? "Nada marcado" : contar(totais.quantidade, "item marcado", "itens marcados")}</strong>
            <span>
              Libera até{" "}
              <b aria-label={formatarBytesFalado(totais.definitivo)}>{formatarBytes(totais.definitivo)}</b> de verdade
            </span>
            <span className="linha2">
              Vai para a Lixeira:{" "}
              <b aria-label={formatarBytesFalado(totais.lixeira)}>{formatarBytes(totais.lixeira)}</b> (só libera espaço
              quando a Lixeira for esvaziada)
            </span>
            {totais.algumEstimado ? <span className="linha2">Alguns tamanhos são estimados.</span> : null}
          </div>
          <button type="button" className="botao primario" disabled={nada || expirada} onClick={p.onLimpar}>
            Limpar selecionados
          </button>
        </div>
      }
    >
      <div className={`grupo grupo-${grupo}`} onPointerOver={aoApontar} onPointerLeave={() => setAlvo([])}>
        <div className="b-cab">
          <h1 id="titulo-lista" tabIndex={-1}>
            {TITULO_GRUPO[grupo]}
          </h1>
          <p className="suave b-desc">{DESCRICAO_GRUPO[grupo]}</p>
          <div className="sub-titulo">
            <p className="suave">
              Análise de {formatarDiaHora(p.analise.criada_em)}.{" "}
              {expirada
                ? "Ela já ficou velha."
                : `Vale por mais ${contar(minutosRestantes(p.analise.valida_ate, p.agora), "minuto", "minutos")}.`}
            </p>
            <button
              type="button"
              className="texto-botao"
              aria-expanded={teclado}
              aria-controls="dica-teclado"
              onClick={() => setTeclado((t) => !t)}
            >
              <Icone nome="seta" className="seta" />
              Atalhos do teclado
            </button>
          </div>
          <p id="dica-teclado" className="teclado suave" hidden={!teclado}>
            Teclado: Tab e as setas andam pela lista, Espaço marca, Enter abre os detalhes e Ctrl+A marca só o grupo
            Seguro.
          </p>
          {saber ? <p className="b-nota">Este app não desinstala nada. Os programas daqui ficam como estão.</p> : null}
        </div>

        {expirada ? (
          <Caixa tipo="atencao" papel="alert" titulo="Análise velha.">
            O disco pode ter mudado desde então. Analise de novo antes de limpar.{" "}
            <button type="button" className="botao" onClick={p.onAnalisarDeNovo}>
              Analisar de novo
            </button>
          </Caixa>
        ) : null}
        {p.erro ? (
          <Caixa tipo="erro" papel="alert">
            {textoErro(p.erro)}
          </Caixa>
        ) : null}

        {folhas.length ? (
          <Mapa folhas={folhas} saber={saber} alvo={alvo} onApontar={setAlvo} onEscolher={escolherBloco} />
        ) : null}

        <ul className="itens">
          {itens.map((item) => (
            <LinhaItem key={item.codigo} item={item} abertos={abertos} p={p} onAlternarSub={mudar} />
          ))}
        </ul>
      </div>
    </Colunas>
  );
}

function Destino({ destino }: { destino: Item["destino"] }) {
  if (destino === null) return null;
  const volta = destino !== "definitivo";
  return (
    <span className={volta ? "destino volta" : "destino"}>
      {volta ? <Icone nome="volta" /> : null}
      {TEXTO_DESTINO[destino].selo}
    </span>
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

  if (soAviso(item)) {
    return (
      <li className="item" data-item={item.codigo}>
        <div className="linha">
          <span />
          <span className="nome">{item.nome}</span>
        </div>
        <div className="detalhes">
          <p>{item.explicacao}</p>
        </div>
      </li>
    );
  }

  return (
    <li className={`item${bloqueado ? " bloqueado" : ""}`} data-linha data-item={item.codigo}>
      <div className={`linha${p.marcados.has(item.codigo) ? " marcada" : ""}`}>
        {soSaber || temSubs ? (
          <span />
        ) : (
          <input
            id={idCheck}
            type="checkbox"
            data-nav
            checked={p.marcados.has(item.codigo)}
            disabled={!marcavel}
            onChange={() => p.onAlternar(item.codigo)}
            aria-describedby={[
              `desc-${item.codigo}`,
              item.tamanho_estimado && `est-${item.codigo}`,
              item.precisa_admin && `adm-${item.codigo}`,
            ]
              .filter(Boolean)
              .join(" ")}
          />
        )}
        {soSaber || temSubs ? (
          <span className="nome">{item.nome}</span>
        ) : (
          <label htmlFor={idCheck} className="nome">
            {item.nome}
          </label>
        )}
        <span className="arquivos">
          {mostrarArquivos ? contar(item.quantidade_arquivos, "arquivo", "arquivos") : ""}
        </span>
        <span id={`desc-${item.codigo}`}>{soSaber ? null : <Destino destino={item.destino} />}</span>
        <span className="tamanho">{tamanhoTexto(item.tamanho_bytes, item.tamanho_estimado)}</span>
        <button
          type="button"
          className="texto-botao"
          data-detalhes
          aria-expanded={detalhes}
          aria-controls={`det-${item.codigo}`}
          aria-label={`${detalhes ? "Fechar" : "Detalhes"}: ${item.nome}`}
          onClick={() => setDetalhes((d) => !d)}
        >
          <Icone nome="seta" className="seta" />
          {detalhes ? "Fechar" : "Detalhes"}
        </button>
      </div>

      {item.tamanho_estimado || item.precisa_admin || bloqueado || temSubs || item.acao === "abrir_desinstalar" ? (
        <div className="extra">
          {item.tamanho_estimado ? <span id={`est-${item.codigo}`}>estimado</span> : null}
          {item.precisa_admin ? (
            <span id={`adm-${item.codigo}`}>
              <Icone nome="escudo" /> pede permissão do Windows
            </span>
          ) : null}
          {bloqueado ? (
            <>
              <span className="bloqueio">
                <Icone nome="cadeado" /> {TEXTO_BLOQUEIO[item.bloqueio!.codigo]}
              </span>
              {item.bloqueio!.codigo === "navegador_aberto" || item.bloqueio!.codigo === "programa_em_uso" ? (
                <button
                  type="button"
                  className="texto-botao"
                  data-nav
                  disabled={verificando}
                  onClick={() => p.onVerificar(item.codigo)}
                >
                  {verificando ? "Verificando..." : "Já fechei, verificar de novo"}
                </button>
              ) : null}
            </>
          ) : null}
          {temSubs ? (
            <>
              <button
                type="button"
                className="texto-botao"
                data-nav
                data-alternavel={item.codigo}
                aria-expanded={subAberto}
                aria-controls={`subs-${item.codigo}`}
                onClick={() => onAlternarSub(item.codigo, !subAberto)}
              >
                <Icone nome="seta" className="seta" />
                {subAberto ? "Esconder a lista" : "Escolher um a um"} ({item.sub_itens.length})
              </button>
              <span>
                {marcadosDoItem(p.analise, item, p.marcados)} de {item.sub_itens.length} marcados
              </span>
              {item.motivo_listagem ? <span>{TEXTO_MOTIVO_LISTAGEM[item.motivo_listagem]}</span> : null}
            </>
          ) : null}
          {soSaber && item.acao === "abrir_desinstalar" ? (
            <button type="button" className="texto-botao" data-nav onClick={() => p.onAbrirDesinstalar(item.codigo)}>
              Abrir desinstalar do Windows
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

      {temSubs && subAberto ? (
        <ul id={`subs-${item.codigo}`} className="subitens">
          {item.sub_itens.map((s) => (
            <LinhaSub key={s.codigo} sub={s} item={item} p={p} />
          ))}
        </ul>
      ) : null}
    </li>
  );
}

function LinhaSub({ sub, item, p }: { sub: SubItem; item: Item; p: ListaProps }) {
  const idCheck = `marca-${sub.codigo}`;
  const marcavel = podeMarcar(p.analise, sub.codigo);
  return (
    <li className="sub" data-linha data-item={sub.codigo}>
      <div className={`linha${p.marcados.has(sub.codigo) ? " marcada" : ""}`}>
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
        <span className="arquivos">
          {sub.quantidade_arquivos > 0 ? contar(sub.quantidade_arquivos, "arquivo", "arquivos") : ""}
        </span>
        <span>
          <Destino destino={item.destino} />
        </span>
        <span className="tamanho">{tamanhoTexto(sub.tamanho_bytes, sub.tamanho_estimado)}</span>
      </div>
      {sub.caminho_exibicao || item.motivo_listagem === "programa_nao_encontrado" ? (
        <div className="extra">
          {sub.caminho_exibicao ? <span className="caminho">{sub.caminho_exibicao}</span> : null}
          {item.motivo_listagem === "programa_nao_encontrado" ? (
            <span>{TEXTO_MOTIVO_LISTAGEM.programa_nao_encontrado}</span>
          ) : null}
        </div>
      ) : null}
    </li>
  );
}
