import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { PARTES } from "./partes";
import { nomeDaEtapa } from "./textos";

describe("partes da análise", () => {
  it("são as mesmas do motor, na mesma ordem, e todas têm nome", () => {
    const rust = readFileSync(new URL("../src-tauri/src/analise/itens.rs", import.meta.url), "utf8");
    const tarefas = rust.match(/pub const TAREFAS[^=]*=\s*\[([\s\S]*?)\n\];/)![1]!;
    expect([...tarefas.matchAll(/\("(\w+)",/g)].map((m) => m[1])).toEqual([...PARTES]);
    for (const p of PARTES) expect(nomeDaEtapa(p), p).not.toBe(nomeDaEtapa("parte_desconhecida"));
  });
});
