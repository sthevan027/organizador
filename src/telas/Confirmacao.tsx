// Tela 2.4: Confirmação. Só aqui o app pede o "sim" final.
import type { KeyboardEvent } from "react";
import { analiseExpirou, type CodigoErro, type ItemPrevia, type PreviaLimpeza } from "../contrato";
import { contar, formatarBytes, minutosRestantes } from "../formato";
import { AVISO_POR_CODIGO, TEXTO_DESTINO, TEXTO_PULO, textoErro } from "../textos";
import { Caixa, Selo } from "./comum";

export interface ConfirmacaoProps {
  /** `null` enquanto a prévia carrega. */
  previa: PreviaLimpeza | null;
  erro: CodigoErro | null;
  enviando: boolean;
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
      <Selo tipo={i.destino === "definitivo" ? "sem-volta" : "tem-volta"}>{TEXTO_DESTINO[i.destino].selo}</Selo>
      {i.tamanho_estimado ? <Selo tipo="estimado">estimado</Selo> : null}
      {i.precisa_admin ? <Selo tipo="admin">pede permissão do Windows</Selo> : null}
    </li>
  );
}

export function Confirmacao({
  previa,
  erro,
  enviando,
  validaAte,
  agora = new Date(),
  onVoltar,
  onConfirmar,
  onAnalisarDeNovo,
}: ConfirmacaoProps) {
  const venceu = validaAte !== undefined && analiseExpirou({ valida_ate: validaAte }, agora);
  const velha =
    venceu || erro === "analise_expirada" || erro === "analise_ja_usada" || erro === "analise_nao_encontrada";
  // Esc é o mesmo que "Voltar": fechar a confirmação nunca começa uma limpeza.
  const aoTeclar = (ev: KeyboardEvent) => {
    if (ev.key === "Escape" && !enviando) onVoltar();
  };
  const ficam = previa?.itens.filter((i) => i.sera_pulado === null) ?? [];
  const pulados = previa?.itens.filter((i) => i.sera_pulado !== null) ?? [];
  const nadaParaApagar = previa !== null && previa.bytes_total === 0;
  const avisosItens = ficam.map((i) => i.item_pai ?? i.codigo).filter((c, n, t) => t.indexOf(c) === n);

  return (
    <section aria-labelledby="titulo-confirmacao" className="tela" onKeyDown={aoTeclar}>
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
          <div className="totais" role="group" aria-label="Totais">
            <p>
              <strong>Libera até {formatarBytes(previa.bytes_definitivos)} de verdade</strong>
              <br />
              <span className="suave">Apagado de vez. Não dá para recuperar.</span>
            </p>
            <p>
              <strong>Vai para a Lixeira: {formatarBytes(previa.bytes_para_lixeira)}</strong>
              <br />
              <span className="suave">Dá para recuperar. Só libera espaço quando a Lixeira for esvaziada.</span>
            </p>
          </div>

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

          <h2>Vai ser apagado ({ficam.length})</h2>
          {ficam.length === 0 ? (
            <Caixa tipo="info">Nada para apagar: todos os itens marcados serão pulados.</Caixa>
          ) : (
            <ul className="lista-previa">
              {ficam.map((i) => (
                <Linha key={i.codigo} i={i} />
              ))}
            </ul>
          )}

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

      <p className="acoes">
        <button type="button" onClick={onVoltar} autoFocus>
          Voltar
        </button>
        {velha ? (
          <button type="button" className="primario" onClick={onAnalisarDeNovo}>
            Analisar de novo
          </button>
        ) : (
          <button
            type="button"
            className="perigo"
            disabled={previa === null || nadaParaApagar || enviando || erro !== null}
            onClick={onConfirmar}
          >
            {enviando ? "Começando..." : "Apagar o que marquei"}
          </button>
        )}
      </p>
    </section>
  );
}
