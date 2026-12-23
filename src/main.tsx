import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { motorReal, type Motor } from "./comandos";
import "./App.css";

/**
 * O app de verdade usa sempre o motor real. Os dados de exemplo (e o seletor de
 * situação) só existem no modo de desenvolvimento, aberto num navegador sem o
 * Tauri. Na versão final esse trecho é descartado na construção.
 */
async function escolher(): Promise<{ motor: Motor; topo?: React.ReactNode }> {
  if (import.meta.env.DEV && !("__TAURI_INTERNALS__" in window)) {
    const { criarMotorExemplo } = await import("./motorExemplo");
    const { SeletorCenario } = await import("./SeletorCenario");
    const exemplo = criarMotorExemplo();
    return { motor: exemplo, topo: <SeletorCenario motor={exemplo} /> };
  }
  return { motor: motorReal };
}

void escolher().then(({ motor, topo }) => {
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <App motor={motor} topo={topo} />
    </React.StrictMode>,
  );
});
