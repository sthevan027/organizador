import { describe, expect, it } from "vitest";
import { contar, formatarBytes, formatarDiaHora } from "./formato";

describe("formatarBytes", () => {
  it("usa GB com vírgula e MB para valores pequenos", () => {
    expect(formatarBytes(6.4 * 1024 ** 3)).toBe("6,4 GB");
    expect(formatarBytes(20 * 1024 ** 2)).toBe("20 MB");
    expect(formatarBytes(0)).toBe("0 MB");
    expect(formatarBytes(10)).toBe("menos de 1 MB");
  });

  it("usa base 1024, como o Explorer do Windows", () => {
    expect(formatarBytes(1024 ** 3)).toBe("1,0 GB");
    expect(formatarBytes(1_000_000_000)).toBe("0,9 GB");
    expect(formatarBytes(1024 ** 2)).toBe("1 MB");
  });

  it("limite entre MB e GB: abaixo de 0,1 GB fica em MB", () => {
    const decimo = 1024 ** 3 / 10;
    expect(formatarBytes(Math.ceil(decimo))).toBe("0,1 GB");
    expect(formatarBytes(Math.floor(decimo) - 1)).toBe("102 MB");
  });
});

describe("contar", () => {
  it("usa singular e plural", () => {
    expect(contar(1, "arquivo", "arquivos")).toBe("1 arquivo");
    expect(contar(3, "arquivo", "arquivos")).toBe("3 arquivos");
  });
});

describe("formatarDiaHora", () => {
  it("devolve dia/mês e hora", () => {
    expect(formatarDiaHora("2026-12-21T10:15:00Z", "UTC")).toBe("21/12 às 10:15");
  });
});
