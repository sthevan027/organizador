import { describe, expect, it } from "vitest";
import { contar, formatarBytes, formatarDiaHora } from "./formato";

describe("formatarBytes", () => {
  it("usa GB com vírgula e MB para valores pequenos", () => {
    expect(formatarBytes(6_400_000_000)).toBe("6,4 GB");
    expect(formatarBytes(20_000_000)).toBe("20 MB");
    expect(formatarBytes(0)).toBe("0 MB");
    expect(formatarBytes(10)).toBe("menos de 1 MB");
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
