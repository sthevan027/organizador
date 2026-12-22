// Quando o botão que tinha o foco some ou fica desativado, o foco cairia no <body>.
import { useEffect, useRef } from "react";

/** Só é "perdido" se a pessoa não está em outro controle: aí o foco não é roubado. */
export function focoPerdido(ativo: Element | null): boolean {
  return ativo === null || ativo.tagName === "BODY" || ativo.matches(":disabled");
}

/** Quando `chave` muda (nunca no primeiro desenho), devolve um foco perdido ao alvo. */
export function useResgatarFoco(chave: string, alvo: () => HTMLElement | null | undefined) {
  const anterior = useRef(chave);
  useEffect(() => {
    if (anterior.current === chave) return;
    anterior.current = chave;
    if (focoPerdido(document.activeElement)) alvo()?.focus();
  });
}
