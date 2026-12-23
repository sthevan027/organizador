// Botão "Religar hibernação". O comando é lento e o Windows pede permissão antes.
import { useRef, useState } from "react";
import type { CodigoErro } from "../contrato";
import { useResgatarFoco } from "../foco";
import { JanelaPermissao } from "../JanelaPermissao";
import { textoErro } from "../textos";
import { Caixa } from "./comum";

export type EstadoReligar = { t: "parado" } | { t: "esperando" } | { t: "ok" } | { t: "erro"; codigo: CodigoErro | null };

/**
 * Ao chegar numa tela que mostra o botão (nova limpeza ou Ajustes), o resultado de um religar antigo
 * some. Se o Windows ainda está pedindo permissão, o estado fica como está.
 */
export function religarAoEntrarNaTela(estado: EstadoReligar, tela: string): EstadoReligar {
  if (estado.t === "esperando") return estado;
  return tela === "limpando" || tela === "aviso" ? { t: "parado" } : estado;
}

export const TEXTO_RELIGAR_AVISO = "O Windows vai pedir sua permissão para ligar a hibernação de novo.";
export const TEXTO_RELIGAR_ESPERANDO = "Esperando a permissão do Windows…";
export const TEXTO_RELIGAR_OK = "Hibernação ligada de novo.";

/** "Nada mudou" só quando a permissão foi negada: se o comando falhou ou demorou, não dá para saber. */
export function textoErroReligar(codigo: CodigoErro | null): string {
  const semConfirmacao = "Não conseguimos confirmar se a hibernação foi ligada.";
  // O texto geral deste código diz a mesma coisa: aqui fica só a frase da hibernação.
  if (codigo === "resultado_incerto") return semConfirmacao;
  return `${textoErro(codigo)} ${codigo === "admin_negado" ? "Nada mudou." : semConfirmacao}`;
}

export function ReligarHibernacao({ estado, onReligar }: { estado: EstadoReligar; onReligar(): void }) {
  const esperando = estado.t === "esperando";
  const [janela, setJanela] = useState(false);
  const grupo = useRef<HTMLDivElement>(null);
  useResgatarFoco(estado.t, () => grupo.current?.querySelector<HTMLElement>("[data-foco]"));
  return (
    <div ref={grupo} className="religar" role="group" aria-label="Religar hibernação">
      <p className="suave">{TEXTO_RELIGAR_AVISO}</p>
      <p>
        <button type="button" className="botao" onClick={() => setJanela(true)} disabled={esperando || estado.t === "ok"} aria-busy={esperando}>
          {esperando ? "Esperando..." : "Religar hibernação"}
        </button>
      </p>
      {janela && estado.t !== "esperando" && estado.t !== "ok" ? (
        <JanelaPermissao
          classeContinuar="primario"
          onVoltar={() => setJanela(false)}
          onContinuar={() => {
            setJanela(false);
            onReligar();
          }}
        >
          <p>Para ligar a hibernação de novo, o Windows precisa da sua permissão. Se você disser Não, nada muda.</p>
        </JanelaPermissao>
      ) : null}
      {esperando ? (
        <p role="status" tabIndex={-1} data-foco>{TEXTO_RELIGAR_ESPERANDO}</p>
      ) : null}
      {estado.t === "ok" ? <Caixa tipo="info" papel="status" foco>{TEXTO_RELIGAR_OK}</Caixa> : null}
      {estado.t === "erro" ? (
        <Caixa tipo="erro" papel="alert" foco>
          {textoErroReligar(estado.codigo)}
        </Caixa>
      ) : null}
    </div>
  );
}
