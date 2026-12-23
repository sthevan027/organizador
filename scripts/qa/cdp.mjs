// Avalia uma expressao na janela do app INSTALADO (porta de depuracao). So roda na CI.
const expr = process.argv[2];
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
const js = (expression) =>
  new Promise((ok) => {
    espera.set(++id, ok);
    ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, returnByValue: true, awaitPromise: true } }));
  }).then((r) => r.result.result.value);
for (let i = 0; i < 60 && !(await js("!!window.__TAURI_INTERNALS__?.invoke")); i++) await dorme(500);
const r = await js(`(async () => { try { return { ok: (await (${expr})) ?? null }; } catch (e) { return { erro: e?.codigo ?? String(e) }; } })()`);
console.log(JSON.stringify(r));
ws.close();
