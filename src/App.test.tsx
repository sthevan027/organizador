import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { App } from "./App";

describe("App", () => {
  it("mostra o título e avisa que nada é apagado sem aprovação", () => {
    const html = renderToStaticMarkup(<App />);
    expect(html).toContain("Organizador");
    expect(html).toContain("Nada é apagado sem a sua aprovação");
  });
});
