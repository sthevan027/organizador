// Desenhos em pixel do visual B1: ícones, mascote e marca.
const ICONES = {
  seta: ["..#.....", "..##....", "..###...", "..####..", "..###...", "..##....", "..#.....", "........"],
  visto: [".......#", "......##", ".....##.", "#...##..", "##.##...", ".###....", "..#.....", "........"],
  volta: ["..#.....", ".##.....", "######..", ".##...#.", "..#...#.", "......#.", "..####..", "........"],
  xis: ["##....##", "###..###", ".######.", "..####..", "..####..", ".######.", "###..###", "##....##"],
  cadeado: ["..####..", ".#....#.", ".#....#.", "########", "########", "###..###", "###..###", "########"],
  escudo: ["...##...", "########", "########", "########", "########", ".######.", "..####..", "...##..."],
  alerta: ["...##...", "...##...", "..#..#..", "..#..#..", ".##..##.", ".######.", "###..###", "########"],
};

export function Icone({ nome, className }: { nome: keyof typeof ICONES; className?: string }) {
  const d = ICONES[nome].flatMap((l, y) => [...l].map((c, x) => (c === "#" ? `M${x} ${y}h1v1h-1z` : ""))).join("");
  return (
    <svg className={className ? `ico ${className}` : "ico"} data-icone={nome} width="16" height="16" viewBox="0 0 8 8" shapeRendering="crispEdges" fill="currentColor" aria-hidden="true">
      <path d={d} />
    </svg>
  );
}

const COR: Record<string, string> = {
  K: "traco", V: "corpo", v: "corpo-escuro", S: "metal", L: "rotulo", P: "bochecha", O: "palha", o: "palha-escura", B: "cabo",
};
const DISCO = [
  ".KKKKKKKKKKKKK..", "KVVKSSSSSSKVVVK.", "KVVKSSSKKSKVVVVK", "KVVKSSSKKSKVVVVK", "KVVKSSSKKSKVVVVK", "KVVKKKKKKKKVVVVK",
  "KVVVVVVVVVVVVVvK", "KVLLLLLLLLLLLLvK", "KVLLLLLLLLLLLLvK", "KVLLKKLLLLKKLLvK", "KVLLKKLLLLKKLLvK", "KVPPLLLLLLLLPPvK",
  "KVLLLLKLLKLLLLvK", "KVLLLLLKKLLLLLvK", "KVLLLLLLLLLLLLvK", "KvvvvvvvvvvvvvvK", ".KKKKKKKKKKKKKK.", "...KK......KK...",
  "..KKK......KKK..",
];
const VASSOURA = [
  "", "", ".....BB", ".....BB", ".....BB", ".....BB", ".....BB", ".....BB", ".....BB", ".....BB", "KKKKKBBK", "KKKKKBBK",
  ".....BB", "...KKKKKK", "...KOOoOK", "..KOoOOoOK", "..KOoOOoOK", ".KOOoOOoOOK", ".KKKKKKKKKK",
];
const LOGO = ["KKKKKKK.", "KVSSKVVK", "KVSSKVVK", "KVVVVVVK", "KVLLLLVK", "KVLLLLVK", "KVLLLLVK", "KKKKKKKK"];
const POEIRA = [[28, 17], [29, 18], [30, 16], [31, 18]];

// Um retângulo por trecho horizontal da mesma cor.
function pixels(linhas: string[], dx = 0) {
  return linhas.flatMap((l, y) =>
    [...l.matchAll(/([^.])\1*/g)].map((m) => (
      <rect key={`${dx}-${y}-${m.index}`} x={dx + m.index} y={y} width={m[0].length} height="1" fill={`var(--${COR[m[1]]})`} />
    )),
  );
}

export function Mascote({ t = 7 }: { t?: number }) {
  return (
    <div className="boneco" aria-hidden="true">
      <svg width={32 * t} height={19 * t} viewBox="0 0 32 19" shapeRendering="crispEdges">
        {pixels(DISCO)}
        <rect x="16" y="10" width="2" height="2" fill="var(--traco)" />
        <g className="vassoura">{pixels(VASSOURA, 16)}</g>
        {POEIRA.map(([x, y]) => <rect key={x} x={x} y={y} width="1" height="1" fill="var(--bloco-a)" />)}
      </svg>
    </div>
  );
}

export const Logo = () => (
  <svg width="24" height="24" viewBox="0 0 8 8" shapeRendering="crispEdges" aria-hidden="true">{pixels(LOGO)}</svg>
);
