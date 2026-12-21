// Formatação de tamanhos, datas e contagens em português do Brasil.

// Base 1024, como o Explorer do Windows (que escreve "GB" e "MB" mesmo assim).
const MB = 1024 * 1024;
const GB = 1024 * MB;

/** GB com vírgula e uma casa; abaixo de 0,1 GB, em MB. */
export function formatarBytes(n: number): string {
  if (n <= 0) return "0 MB";
  if (n >= GB / 10) {
    const gb = (n / GB).toLocaleString("pt-BR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    return `${gb} GB`;
  }
  if (n >= MB) return `${Math.round(n / MB)} MB`;
  return "menos de 1 MB";
}

/** Para leitor de tela: "1,2 gigabytes". */
export function formatarBytesFalado(n: number): string {
  return formatarBytes(n).replace(" GB", " gigabytes").replace(" MB", " megabytes");
}

export function contar(n: number, singular: string, plural: string): string {
  return `${n.toLocaleString("pt-BR")} ${n === 1 ? singular : plural}`;
}

function partes(iso: string, opcoes: Intl.DateTimeFormatOptions, fuso?: string) {
  const mapa: Record<string, string> = {};
  for (const p of new Intl.DateTimeFormat("pt-BR", { ...opcoes, timeZone: fuso }).formatToParts(new Date(iso))) {
    mapa[p.type] = p.value;
  }
  return mapa;
}

/** "21/12" */
export function formatarDia(iso: string, fuso?: string): string {
  const p = partes(iso, { day: "2-digit", month: "2-digit" }, fuso);
  return `${p.day}/${p.month}`;
}

/** "21/12 às 10:15" */
export function formatarDiaHora(iso: string, fuso?: string): string {
  const p = partes(iso, { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }, fuso);
  return `${p.day}/${p.month} às ${p.hour}:${p.minute}`;
}

/** "03/2026" */
export function formatarMesAno(iso: string, fuso?: string): string {
  const p = partes(iso, { month: "2-digit", year: "numeric" }, fuso);
  return `${p.month}/${p.year}`;
}

/** A análise vale 30 minutos: nunca mostramos mais que isso, mesmo se o relógio estiver adiantado. */
export const VALIDADE_MINUTOS = 30;

export function minutosRestantes(validaAte: string, agora: Date): number {
  const minutos = Math.ceil((new Date(validaAte).getTime() - agora.getTime()) / 60_000);
  return Math.min(VALIDADE_MINUTOS, Math.max(0, minutos));
}

export function duasCasas(n: number): string {
  return String(n).padStart(2, "0");
}
