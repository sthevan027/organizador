// Janela do app que explica o pedido de permissão antes de o Windows abrir a dele.
// Nada é chamado antes de "Continuar"; Voltar e Esc só fecham a janela.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Icone } from "./arte";
import type { PreviaLimpeza } from "./contrato";
import { formatarBytes } from "./formato";

const TEXTO_ITEM: Record<string, string> = {
  temporarios_windows: "Apaga arquivos temporários do Windows com mais de 7 dias. Não tem volta.",
  componentes_windows:
    "Remove versões antigas de componentes, com a ferramenta oficial do Windows. Pode demorar e não tem volta.",
  hibernacao:
    "Desliga a hibernação e a inicialização rápida e apaga o arquivo delas. Dá para religar depois.",
};

/** Só os itens da prévia que pedem administrador. Vazio: a limpeza começa direto, sem janela. */
export function itensComAdmin(previa: PreviaLimpeza) {
  return previa.itens
    .filter((i) => i.sera_pulado === null && previa.com_admin.includes(i.codigo))
    .map((i) => ({ codigo: i.codigo, nome: i.nome, tamanho: i.tamanho_bytes, texto: TEXTO_ITEM[i.codigo] ?? "Precisa da permissão do Windows." }));
}

/** Um segundo clique não repete a ação. */
export function umaVez(acao: () => void): () => void {
  let foi = false;
  return () => {
    if (foi) return;
    foi = true;
    acao();
  };
}

/** Clicar fora (no fundo da janela) não tira o foco do botão em que a pessoa estava. */
export function manterFocoNoClique(e: { target: unknown; currentTarget: unknown; preventDefault(): void }) {
  if (e.target === e.currentTarget) e.preventDefault();
}

/** Devolve o foco a quem abriu a janela. Se a tela mudou de largura, o botão foi recriado: vale o de mesmo texto. */
export function devolverFoco(quemAbriu: unknown, rotulo: string | null | undefined, doc?: Pick<Document, "querySelectorAll">) {
  const alvo = quemAbriu as HTMLElement | null;
  if (!alvo?.focus) return;
  if (alvo.isConnected) return alvo.focus();
  const botoes = Array.from((doc ?? document).querySelectorAll<HTMLButtonElement>("main button"));
  botoes.find((b) => b.textContent === rotulo)?.focus();
}

export function JanelaPermissao({
  children,
  classeContinuar,
  onVoltar,
  onContinuar,
}: {
  children: ReactNode;
  classeContinuar: "primario" | "perigo";
  onVoltar(): void;
  onContinuar(): void;
}) {
  const janela = useRef<HTMLDialogElement>(null);
  const voltar = useRef<HTMLButtonElement>(null);
  const continuar = useRef(onContinuar);
  continuar.current = onContinuar;
  const umClique = useRef(umaVez(() => continuar.current()));

  // Lido no primeiro desenho, quando o foco ainda está no botão que abriu a janela.
  const [quemAbriu] = useState(() => (typeof document === "undefined" ? null : document.activeElement));
  const [rotulo] = useState(() => quemAbriu?.textContent);

  useEffect(() => {
    janela.current?.showModal();
    voltar.current?.focus();
    return () => {
      janela.current?.close();
      devolverFoco(quemAbriu, rotulo);
    };
  }, [quemAbriu, rotulo]);

  return (
    <dialog
      ref={janela}
      className="janela"
      aria-labelledby="titulo-permissao"
      aria-modal="true"
      onMouseDown={manterFocoNoClique}
      // O Esc não pode chegar à tela de baixo, que voltaria para a lista.
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          onVoltar();
        }
      }}
      onCancel={(e) => {
        e.preventDefault();
        onVoltar();
      }}
    >
      <h2 id="titulo-permissao">
        <Icone nome="escudo" /> O Windows vai pedir sua permissão
      </h2>
      {children}
      <p className="acoes">
        <button type="button" className="botao" ref={voltar} onClick={onVoltar}>
          Voltar
        </button>
        <button type="button" className={`botao ${classeContinuar}`} onClick={umClique.current}>
          Continuar
        </button>
      </p>
    </dialog>
  );
}

export function ItensComAdmin({ previa }: { previa: PreviaLimpeza }) {
  return (
    <>
      <p>
        Estes itens ficam em áreas protegidas do Windows. Depois de Continuar, a limpeza começa e o Windows abre a
        janela dele, uma vez para cada item desta lista.
      </p>
      <ul className="janela-itens">
        {itensComAdmin(previa).map((i) => (
          <li key={i.codigo}>
            <strong className="par">
              <span>{i.nome}</span>
              <span className="tamanho">{formatarBytes(i.tamanho)}</span>
            </strong>
            <span>{i.texto}</span>
          </li>
        ))}
      </ul>
      <p>Se você disser Não ao Windows, o item fica como está e a limpeza segue com os outros.</p>
    </>
  );
}
