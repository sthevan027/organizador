import { describe, expect, it } from "vitest";
import { paginaDoHistorico, temMaisPaginas, ultimaLimpeza } from "./historico";
import { criarMotorExemplo } from "./motorExemplo";

const motor = () => criarMotorExemplo({ passoMs: 0 });

describe("histórico: páginas a partir de 1", () => {
  it("o Início mostra a última limpeza", async () => {
    expect((await ultimaLimpeza(motor()))?.limpeza_id).toBe("limpeza_exemplo_antiga_2");
  });

  it("com uma página só, traz tudo e não oferece mais", async () => {
    const pg = await paginaDoHistorico(motor(), 1);
    expect(pg.limpezas).toHaveLength(2);
    expect(temMaisPaginas(pg.pagina, pg.total_paginas)).toBe(false);
  });

  it("ver mais vai até a última página, sem repetir item", async () => {
    const m = motor();
    let pg = await paginaDoHistorico(m, 1, 1);
    const ids = pg.limpezas.map((l) => l.limpeza_id);
    while (temMaisPaginas(pg.pagina, pg.total_paginas)) {
      pg = await paginaDoHistorico(m, pg.pagina + 1, 1);
      ids.push(...pg.limpezas.map((l) => l.limpeza_id));
    }
    expect(ids).toEqual(["limpeza_exemplo_antiga_2", "limpeza_exemplo_antiga_1"]);
  });

  it("o motor de exemplo recusa o mesmo que o motor real", async () => {
    for (const [pagina, por_pagina] of [[0, null], [1, 0], [1, 101], [2, null]] as const) {
      await expect(motor().historico({ pagina, por_pagina })).rejects.toMatchObject({ codigo: "pagina_invalida" });
    }
    await expect(motor().historico({ pagina: 1, por_pagina: 100 })).resolves.toMatchObject({ pagina: 1 });
  });
});
