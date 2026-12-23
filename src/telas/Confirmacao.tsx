// Tela 2.4: Confirmação. Só aqui o app pede o "sim" final.
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Icone } from "../arte";
import { ItensComAdmin, itensComAdmin, JanelaPermissao } from "../JanelaPermissao";
import { analiseExpirou, type CodigoErro, type ItemPrevia, type PreviaLimpeza } from "../contrato";
import { contar, formatarBytes, minutosRestantes } from "../formato";
import { AVISO_POR_CODIGO, TEXTO_PULO, textoErro } from "../textos";
import { Caixa, Colunas, Selo } from "./comum";

export interface ConfirmacaoProps {
  /** `null` enquanto a prévia carrega. */
  previa: PreviaLimpeza | null;
  erro: CodigoErro | null;
  enviando: boolean;
  /** Quantas vezes a prévia foi refeita porque a lista mudou. */
  refeita?: number;
  /** Fim da validade da análise (`valida_ate`). Sem ele, a tela não fala de prazo. */
  validaAte?: string;
  agora?: Date;
  onVoltar(): void;
  onConfirmar(): void;
  onAnalisarDeNovo(): void;
}

function Linha({ i }: { i: ItemPrevia }) {
  return (
    <li>
      <span className="nome">{i.nome}</span>
      <span className="tamanho">{formatarBytes(i.tamanho_bytes)}</span>
      {i.tamanho_estimado ? <Selo tipo="estimado">estimado</Selo> : null}
      {i.precisa_admin ? <Selo tipo="admin">pede permissão do Windows</Selo> : null}
    </li>
  );
}

export function Confirmacao({
  previa,
  erro,
  enviando,
  refeita,
  validaAte,
  agora = new Date(),
  onVoltar,
  onConfirmar,
  onAnalisarDeNovo,
}: ConfirmacaoProps) {
  const [janela, setJanela] = useState(false);
  const [venceuNoClique, setVenceuNoClique] = useState(false);
  const voltar = useRef<HTMLButtonElement>(null);
  // Foco inicial em "Voltar". Em uma coluna só ele fica depois da lista: focar ali abriria a tela
  // rolada para baixo, então o foco vai para o título.
  useEffect(() => {
    const main = voltar.current?.closest("main");
    if (main && getComputedStyle(main).flexDirection === "column") {
      main.querySelector("h1")?.focus({ preventScroll: true });
    } else voltar.current?.focus();
  }, []);
  // Depois do efeito acima: quando a lista mudou, o foco fica na mensagem que explica isso.
  useEffect(() => {
    if (refeita) voltar.current?.closest("main")?.querySelector<HTMLElement>("[data-foco]")?.focus();
  }, [refeita]);
  const expirou = (quando: Date) => validaAte !== undefined && analiseExpirou({ valida_ate: validaAte }, quando);
  const velha =
    venceuNoClique ||
    expirou(agora) ||
    erro === "analise_expirada" ||
    erro === "analise_ja_usada" ||
    erro === "analise_nao_encontrada";
  // Esc é o mesmo que "Voltar": fechar a confirmação nunca começa uma limpeza.
  const aoTeclar = (ev: KeyboardEvent) => {
    if (ev.key === "Escape" && !enviando) onVoltar();
  };
  const ficam = previa?.itens.filter((i) => i.sera_pulado === null) ?? [];
  const pulados = previa?.itens.filter((i) => i.sera_pulado !== null) ?? [];
  const semVolta = ficam.filter((i) => i.destino === "definitivo");
  const temVolta = ficam.filter((i) => i.destino !== "definitivo");
  const nadaParaApagar = previa !== null && previa.bytes_total === 0;
  const avisosItens = ficam.map((i) => i.item_pai ?? i.codigo).filter((c, n, t) => t.indexOf(c) === n);
  const pedeAdmin = previa !== null && itensComAdmin(previa).length > 0;

  return (
    <Colunas
      rotuladoPor="titulo-confirmacao"
      onKeyDown={aoTeclar}
      peNoFim
      lado={
        previa ? (
          <div className="b-total" role="group" aria-label="Totais">
            <p>
              Libera até <strong className="b-grande">{formatarBytes(previa.bytes_definitivos)}</strong> de verdade
            </p>
            <p>Vai para a Lixeira: {formatarBytes(previa.bytes_para_lixeira)}</p>
          </div>
        ) : null
      }
      pe={
        <>
          <button type="button" className="botao" onClick={onVoltar} ref={voltar}>
            Voltar
          </button>
          {velha ? (
            <button type="button" className="botao primario" onClick={onAnalisarDeNovo}>
              Analisar de novo
            </button>
          ) : (
            <button
              type="button"
              className="botao perigo"
              disabled={previa === null || nadaParaApagar || enviando || erro !== null}
              onClick={() => (pedeAdmin ? setJanela(true) : onConfirmar())}
            >
              {enviando ? "Começando..." : "Apagar o que marquei"}
            </button>
          )}
        </>
      }
    >
      <h1 id="titulo-confirmacao" tabIndex={-1}>
        Confira antes de apagar
      </h1>

      <p className="suave">
        Nada é apagado até você clicar em "Apagar o que marquei". Voltar, ou a tecla Esc, não apaga nada.
      </p>
      {validaAte !== undefined && !velha ? (
        <p className="suave">
          Esta análise vale por mais {contar(minutosRestantes(validaAte, agora), "minuto", "minutos")} e serve para uma
          limpeza só. Só uma limpeza roda de cada vez.
        </p>
      ) : null}

      {refeita ? (
        <Caixa tipo="atencao" papel="alert" foco>
          {textoErro("previa_invalida")}
        </Caixa>
      ) : null}

      {erro ? (
        <Caixa tipo={velha ? "atencao" : "erro"} papel="alert">
          {textoErro(erro)}
        </Caixa>
      ) : velha ? (
        <Caixa tipo="atencao" papel="alert">
          {textoErro("analise_expirada")}
        </Caixa>
      ) : null}

      {previa === null && !erro ? <p role="status">Calculando o que vai acontecer...</p> : null}

      {previa ? (
        <>
          {previa.com_admin.length > 0 ? (
            <Caixa tipo="atencao" titulo="O Windows vai pedir permissão.">
              Um ou mais itens precisam da sua permissão de administrador. Se você negar, eles ficam como estão.
            </Caixa>
          ) : null}
          {avisosItens
            .filter((c) => AVISO_POR_CODIGO[c])
            .map((c) => (
              <Caixa key={c} tipo="atencao">
                {AVISO_POR_CODIGO[c]}
              </Caixa>
            ))}
          {ficam.some((i) => i.codigo === "lixeira") ? (
            <Caixa tipo="atencao">
              A Lixeira é esvaziada antes de qualquer outro item ir para ela. Isso não tem volta.
            </Caixa>
          ) : null}

          {ficam.length === 0 ? (
            <Caixa tipo="info">Nada para apagar: todos os itens marcados serão pulados.</Caixa>
          ) : null}
          {semVolta.length > 0 ? (
            <section className="parte">
              <header>
                <span className="selo-parte">
                  <Icone nome="xis" />
                </span>
                <h2>Sem volta ({semVolta.length})</h2>
                <span className="soma">Libera até {formatarBytes(previa.bytes_definitivos)} de verdade</span>
              </header>
              <p className="suave">Apagado de vez. Não dá para recuperar.</p>
              <ul className="lista-previa">
                {semVolta.map((i) => <Linha key={i.codigo} i={i} />)}
              </ul>
            </section>
          ) : null}
          {temVolta.length > 0 ? (
            <section className="parte volta">
              <header>
                <span className="selo-parte">
                  <Icone nome="volta" />
                </span>
                <h2>Tem volta ({temVolta.length})</h2>
                <span className="soma">Vai para a Lixeira: {formatarBytes(previa.bytes_para_lixeira)}</span>
              </header>
              <p className="suave">Dá para recuperar. Só libera espaço quando a Lixeira for esvaziada.</p>
              <ul className="lista-previa">
                {temVolta.map((i) => <Linha key={i.codigo} i={i} />)}
              </ul>
            </section>
          ) : null}

          {pulados.length > 0 ? (
            <>
              <h2>Serão pulados ({pulados.length})</h2>
              <p className="suave">Estes não entram em nenhum total acima.</p>
              <ul className="lista-previa">
                {pulados.map((i) => (
                  <li key={i.codigo}>
                    <span className="nome">{i.nome}</span>
                    <span className="suave">{TEXTO_PULO[i.sera_pulado!]}</span>
                  </li>
                ))}
              </ul>
            </>
          ) : null}
        </>
      ) : null}

      {janela && previa && !velha && !enviando && erro === null ? (
        <JanelaPermissao
          classeContinuar="perigo"
          onVoltar={() => setJanela(false)}
          onContinuar={() => {
            setJanela(false);
            // A análise pode ter vencido com a janela aberta: aí nada é apagado.
            if (expirou(new Date())) setVenceuNoClique(true);
            else onConfirmar();
          }}
        >
          <ItensComAdmin previa={previa} />
        </JanelaPermissao>
      ) : null}
    </Colunas>
  );
}
