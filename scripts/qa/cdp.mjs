// Fala com a janela do app INSTALADO pela porta de depuracao. So roda na CI.
//   node cdp.mjs <expressao>                       avalia (com os ajudantes __t)
//   node cdp.mjs @foto <arquivo> <light|dark> <largura> <altura>
//   node cdp.mjs @tecla <Tab|Enter|ShiftTab>
import { writeFileSync } from "node:fs";

if (!process.env.GITHUB_ACTIONS || process.env.RUNNER_ENVIRONMENT !== "github-hosted") throw new Error("Recusado: so roda na CI.");
const [expr, ...resto] = process.argv.slice(2);
const dorme = (ms) => new Promise((r) => setTimeout(r, ms));
let alvo;
for (let i = 0; i < 90 && !alvo; i++) {
  try {
    const l = await (await fetch("http://127.0.0.1:9222/json")).json();
    alvo = l.find((a) => a.type === "page" && a.webSocketDebuggerUrl);
  } catch {}
  if (!alvo) await dorme(1000);
}
if (!alvo) throw new Error("a janela do app nao abriu a porta de depuracao");
const ws = new WebSocket(alvo.webSocketDebuggerUrl);
await new Promise((ok, erro) => { ws.onopen = ok; ws.onerror = erro; });
let id = 0;
const espera = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); espera.get(d.id)?.(d); };
const cdp = (method, params = {}) =>
  new Promise((ok) => { espera.set(++id, ok); ws.send(JSON.stringify({ id, method, params })); }).then((r) => r.result);
const js = async (expression) =>
  (await cdp("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true })).result.value;
for (let i = 0; i < 60 && !(await js("!!window.__TAURI_INTERNALS__?.invoke && !!document.querySelector('main')")); i++) await dorme(500);

const AJUDANTES = `window.__t = {
  vis: (e) => e.getClientRects().length > 0,
  botoes() { return [...document.querySelectorAll('button')].filter(this.vis).map((b) => b.textContent.trim() + (b.getAttribute('aria-disabled') ? ' [off]' : b.disabled ? ' [disabled]' : '')); },
  clica(t) { const b = [...document.querySelectorAll('button')].find((b) => this.vis(b) && b.textContent.trim() === t); b?.click(); return !!b; },
  async ate(t, s = 30) { for (let i = 0; i < s * 10; i++) { if (document.body.innerText.includes(t)) return true; await new Promise((r) => setTimeout(r, 100)); } return false; },
  tela() { return {
    titulo: document.querySelector('h1')?.innerText ?? '',
    botoes: this.botoes(),
    alertas: [...document.querySelectorAll('[role=alert]')].map((e) => e.innerText.trim()),
    foco: (document.activeElement?.tagName ?? '') + ' ' + (document.activeElement?.innerText ?? '').trim().slice(0, 60),
    barra: [...document.querySelectorAll('[role=progressbar]')].map((e) => ({ nome: e.ariaLabel, classe: e.className, agora: e.getAttribute('aria-valuenow'), max: e.getAttribute('aria-valuemax') })),
    texto: document.querySelector('main').innerText.replace(/\\s+/g, ' '),
  }; },
};`;

if (expr === "@foto") {
  const [arquivo, tema, largura, altura] = resto;
  await cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: tema }] });
  await cdp("Emulation.setDeviceMetricsOverride", { width: +largura, height: +altura, deviceScaleFactor: 1, mobile: false });
  await dorme(800);
  const medida = await js(`(() => { const d = document.documentElement; return { sobraLateral: d.scrollWidth - d.clientWidth, fundo: getComputedStyle(document.querySelector('.app') ?? document.body).backgroundColor, botoes: [...document.querySelectorAll('button')].filter((b) => b.getClientRects().length).map((b) => { const r = b.getBoundingClientRect(); return r.right <= innerWidth + 1 && r.left >= -1; }).every(Boolean) }; })()`);
  const f = await cdp("Page.captureScreenshot", { format: "png" });
  writeFileSync(arquivo, Buffer.from(f.data, "base64"));
  console.log(JSON.stringify({ ok: medida }));
} else if (expr === "@tecla") {
  const t = resto[0];
  const base = t === "Enter"
    ? { key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" }
    : { key: "Tab", code: "Tab", windowsVirtualKeyCode: 9, modifiers: t === "ShiftTab" ? 8 : 0 };
  await cdp("Input.dispatchKeyEvent", { type: base.text ? "keyDown" : "rawKeyDown", ...base });
  await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...base });
  await dorme(200);
  const f = await js(`(() => { const e = document.activeElement; const s = getComputedStyle(e); return { texto: (e.innerText || e.tagName).trim().slice(0, 60), contorno: s.outlineStyle + ' ' + s.outlineWidth }; })()`);
  console.log(JSON.stringify({ ok: f }));
} else {
  await js(AJUDANTES);
  const r = await js(`(async () => { try { return { ok: (await (${expr})) ?? null }; } catch (e) { return { erro: e?.codigo ?? String(e) }; } })()`);
  console.log(JSON.stringify(r));
}
ws.close();
