// Versão instalada, aviso de versão nova e a tela de atualização.
import { instalandoAtualizacao, type EstadoVersao } from "../atualizacao";
import { useResgatarFoco } from "../foco";
import { formatarBytes } from "../formato";
import { textoErro } from "../textos";
import { Barra, Caixa, Colunas } from "./comum";

/** O que está rodando e impede procurar ou instalar. */
export type Bloqueio = "analise" | "limpeza" | "religar" | null;

export const TEXTO_BLOQUEIO_VERSAO: Record<NonNullable<Bloqueio>, string> = {
  analise: "Atualização: espere a análise terminar.",
  limpeza: "Atualização: espere a limpeza terminar.",
  religar: "Atualização: espere a hibernação religar.",
};

export const AVISO_INSTALAR = "O Windows vai pedir permissão e o app vai fechar e reabrir sozinho.";

/** Texto de fora do app: entra como texto puro (o React não interpreta HTML). */
function Novidades({ texto }: { texto: string }) {
  if (!texto.trim()) return null;
  return (
    <div className="novidades" role="region" aria-label="Novidades da versão" tabIndex={0}>
      {texto}
    </div>
  );
}

export function VersaoNoPe({
  estado,
  bloqueio,
  onProcurar,
  onVer,
}: {
  estado: EstadoVersao;
  bloqueio: Bloqueio;
  onProcurar(): void;
  onVer(): void;
}) {
  const instalando = instalandoAtualizacao(estado.fase);
  return (
    <div className="b-versao">
      {estado.versaoAtual ? <span>Versão {estado.versaoAtual}</span> : null}
      <button
        type="button"
        className="texto-botao"
        aria-disabled={bloqueio ? true : undefined}
        aria-describedby={bloqueio ? "versao-bloqueio" : undefined}
        onClick={instalando ? onVer : onProcurar}
      >
        {instalando ? "Ver atualização" : "Procurar atualização"}
      </button>
      {bloqueio ? <small id="versao-bloqueio">{TEXTO_BLOQUEIO_VERSAO[bloqueio]}</small> : null}
    </div>
  );
}

/** Aviso discreto no Início. Não abre janela nem tira o foco. */
export function AvisoVersao({
  estado,
  bloqueio,
  onAtualizar,
  onDepois,
}: {
  estado: EstadoVersao;
  bloqueio: Bloqueio;
  onAtualizar(): void;
  onDepois(): void;
}) {
  const fase = estado.fase;
  const nova = fase.t === "disponivel" && !estado.adiada ? fase : null;
  return (
    <>
      <p className="so-leitor" role="status">
        {nova ? `Há uma versão nova: ${nova.versao}.` : ""}
      </p>
      {nova ? (
        <section className="caixa caixa-info aviso-versao" aria-labelledby="titulo-versao-nova">
          <div>
            <h2 id="titulo-versao-nova">Versão {nova.versao} disponível</h2>
            <Novidades texto={nova.novidades} />
            <p className="suave">{bloqueio ? TEXTO_BLOQUEIO_VERSAO[bloqueio] : AVISO_INSTALAR}</p>
            <p className="acoes">
              <button type="button" className="botao" aria-disabled={bloqueio ? true : undefined} onClick={onAtualizar}>
                Atualizar agora
              </button>
              <button
                type="button"
                className="texto-botao"
                onClick={() => {
                  onDepois();
                  // O botão some junto com o aviso: o foco volta para o título.
                  document.getElementById("titulo-inicio")?.focus();
                }}
              >
                Depois
              </button>
            </p>
          </div>
        </section>
      ) : null}
    </>
  );
}

export function TelaAtualizacao({
  estado,
  bloqueio,
  onProcurar,
  onAtualizar,
}: {
  estado: EstadoVersao;
  bloqueio: Bloqueio;
  onProcurar(): void;
  onAtualizar(): void;
}) {
  const fase = estado.fase;
  const instalando = instalandoAtualizacao(fase);
  const procurando = fase.t === "procurando";
  useResgatarFoco(fase.t, () => document.getElementById("titulo-atualizacao"));
  const situacao =
    fase.t === "procurando"
      ? "Procurando atualização..."
      : fase.t === "em_dia"
        ? "Você já está na versão mais nova."
        : fase.t === "disponivel"
          ? `A versão ${fase.versao} está disponível.`
          : fase.t === "baixando"
            ? `Baixando a versão ${fase.versao}...`
            : fase.t === "instalando"
              ? `Instalando a versão ${fase.versao}...`
              : "";
  return (
    <Colunas
      rotuladoPor="titulo-atualizacao"
      lado={
        <section className="b-bloco">
          <h2>Versão instalada</h2>
          <p>{estado.versaoAtual ?? "Ainda não sabemos."}</p>
        </section>
      }
    >
      <h1 id="titulo-atualizacao" tabIndex={-1}>
        Atualização
      </h1>
      <p className="situacao-versao" role="status">
        {situacao}
      </p>
      {fase.t === "erro_procura" ? (
        <Caixa tipo="erro" papel="alert">
          Não consegui verificar agora. Confira a internet e tente de novo.
        </Caixa>
      ) : null}
      {fase.t === "disponivel" && fase.mudou ? (
        <Caixa tipo="atencao" papel="alert">
          A versão disponível mudou antes da instalação, então nada foi instalado. Confira o número acima e clique em Atualizar agora.
        </Caixa>
      ) : null}
      {fase.t === "erro_instalar" ? (
        <Caixa tipo="erro" papel="alert" titulo={`A versão ${fase.versao} não foi instalada.`}>
          {textoErro(fase.codigo)}
        </Caixa>
      ) : null}
      {fase.t === "baixando" ? (
        <>
          <Barra feitos={fase.baixado} total={fase.total} rotulo="Download da atualização" />
          <p>
            {fase.total ? `${formatarBytes(fase.baixado)} de ${formatarBytes(fase.total)}` : formatarBytes(fase.baixado)}
          </p>
        </>
      ) : null}
      {fase.t === "instalando" ? <Barra feitos={0} total={null} rotulo="Instalação da atualização" /> : null}
      {fase.t === "disponivel" || fase.t === "erro_instalar" ? <Novidades texto={fase.novidades} /> : null}
      {instalando || fase.t === "disponivel" || fase.t === "erro_instalar" ? (
        <Caixa tipo={fase.t === "disponivel" && fase.mudou ? "info" : "atencao"}>{AVISO_INSTALAR}</Caixa>
      ) : null}
      {bloqueio ? <p id="motivo-bloqueio">{TEXTO_BLOQUEIO_VERSAO[bloqueio]}</p> : null}
      {instalando ? null : (
        <p className="acoes">
          {fase.t === "disponivel" || fase.t === "erro_instalar" ? (
            <button
              type="button"
              className="botao primario"
              aria-disabled={bloqueio ? true : undefined}
              aria-describedby={bloqueio ? "motivo-bloqueio" : undefined}
              onClick={onAtualizar}
            >
              {fase.t === "erro_instalar" ? "Tentar de novo" : "Atualizar agora"}
            </button>
          ) : null}
          {/* aria-disabled em vez de disabled: o foco fica no botão enquanto procura. */}
          <button
            type="button"
            className="botao"
            aria-disabled={bloqueio || procurando ? true : undefined}
            aria-describedby={bloqueio ? "motivo-bloqueio" : undefined}
            onClick={onProcurar}
          >
            {fase.t === "erro_procura" ? "Tentar de novo" : "Procurar atualização"}
          </button>
        </p>
      )}
    </Colunas>
  );
}
