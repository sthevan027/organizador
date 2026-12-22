// Botão "Religar hibernação". O comando é lento e o Windows pede permissão antes.
import type { CodigoErro } from "../contrato";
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

export function ReligarHibernacao({ estado, onReligar }: { estado: EstadoReligar; onReligar(): void }) {
  const esperando = estado.t === "esperando";
  return (
    <div className="religar" role="group" aria-label="Religar hibernação">
      <p className="suave">{TEXTO_RELIGAR_AVISO}</p>
      <p>
        <button type="button" onClick={onReligar} disabled={esperando || estado.t === "ok"} aria-busy={esperando}>
          {esperando ? "Esperando..." : "Religar hibernação"}
        </button>
      </p>
      {esperando ? (
        <p role="status">{TEXTO_RELIGAR_ESPERANDO}</p>
      ) : null}
      {estado.t === "ok" ? <Caixa tipo="info" papel="status">{TEXTO_RELIGAR_OK}</Caixa> : null}
      {estado.t === "erro" ? (
        <Caixa tipo="erro" papel="alert">
          {textoErro(estado.codigo)} Nada mudou.
        </Caixa>
      ) : null}
    </div>
  );
}
