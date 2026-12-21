import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { App } from "./App";
import { criarMotorExemplo } from "./motorExemplo";

describe("App", () => {
  it("mostra o título e avisa que nada é apagado sem aprovação", () => {
    const html = renderToStaticMarkup(<App motor={criarMotorExemplo({ passoMs: 0 })} />);
    expect(html).toContain("Organizador");
    expect(html).toContain("Nada é apagado sem a sua aprovação");
  });

  it("avisa na tela que são dados de exemplo", () => {
    const html = renderToStaticMarkup(<App motor={criarMotorExemplo({ passoMs: 0 })} />);
    expect(html).toContain("DADOS DE EXEMPLO");
  });
});
