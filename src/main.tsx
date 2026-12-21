import React from "react";
import ReactDOM from "react-dom/client";
import { App } from "./App";
import { criarMotorExemplo } from "./motorExemplo";
import { SeletorCenario } from "./SeletorCenario";
import "./App.css";

// Tarefa 6: trocar esta linha por `motorReal` (de ./comandos) e remover o seletor.
const motor = criarMotorExemplo();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App motor={motor} topo={<SeletorCenario motor={motor} />} />
  </React.StrictMode>,
);
