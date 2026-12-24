// Dirige a janela do app INSTALADO pela porta de depuracao do WebView2. So roda na CI.
import { writeFileSync } from "node:fs";

if (!process.env.GITHUB_ACTIONS || process.env.RUNNER_ENVIRONMENT !== "github-hosted") throw new Error("Recusado: so roda na CI.");

const [cenario, n] = [process.argv[2], Number(process.argv[3] ?? 0)];
const saida = process.env.QA_SAIDA;
const dorme = (ms) => new Promise((r) => setTimeout(r, ms));
let falhas = 0;
const conferir = (item, ok, obtido = "") => {
  if (!ok) falhas++;
  console.log(`${ok ? "OK  " : "FALHOU"} | ${cenario}${n || ""} | ${item} | ${obtido}`);
};

async function conectar() {
  for (let i = 0; i < 90; i++) {
    try {
      const alvos = await (await fetch("http://127.0.0.1:9222/json")).json();
      const p = alvos.find((a) => a.type === "page" && a.webSocketDebuggerUrl);
      if (p) return p;
    } catch {}
    await dorme(1000);
  }
  throw new Error("a janela do app nao abriu a porta de depuracao");
}
const alvo = await conectar();
const ws = new WebSocket(alvo.webSocketDebuggerUrl);
await new Promise((ok, erro) => { ws.onopen = ok; ws.onerror = erro; });
let id = 0;
const espera = new Map();
ws.onmessage = (m) => { const d = JSON.parse(m.data); espera.get(d.id)?.(d); };
const cdp = (method, params = {}) =>
  new Promise((ok) => { espera.set(++id, ok); ws.send(JSON.stringify({ id, method, params })); });
async function js(expr) {
  const r = await cdp("Runtime.evaluate", { expression: expr, returnByValue: true, awaitPromise: true });
  if (r.result?.exceptionDetails) throw new Error(JSON.stringify(r.result.exceptionDetails));
  return r.result.result.value;
}
async function ate(expr, ms = 30000, oque = expr) {
  const fim = Date.now() + ms;
  while (Date.now() < fim) { if (await js(expr)) return; await dorme(300); }
  throw new Error("esperou demais: " + oque);
}
async function foto(nome) {
  const r = await cdp("Page.captureScreenshot", { format: "png", captureBeyondViewport: true });
  writeFileSync(`${saida}/${nome}.png`, Buffer.from(r.result.data, "base64"));
}
const botao = (t) => `[...document.querySelectorAll('button')].find(b => b.textContent.trim() === ${JSON.stringify(t)})`;
async function clicar(t) { await ate(`!!${botao(t)}`, 30000, "botao " + t); await js(`${botao(t)}.click()`); }
const nav = async (t) => { await js(`[...document.querySelectorAll('nav button')].find(b => b.textContent.trim() === ${JSON.stringify(t)}).click()`); };
const titulo = () => js(`document.querySelector('h1')?.textContent.trim()`);

const BLOCO = `[...document.querySelectorAll('section')].find(s => s.querySelector('h2')?.textContent.trim() === 'Última limpeza')`;
async function inicio() {
  await ate(`!!(${BLOCO}) && !(${BLOCO}).innerText.includes('Lendo')`, 30000, "bloco Ultima limpeza");
  return js(`(${BLOCO}).innerText`);
}
async function historico(via = "nav") {
  if (via === "nav") await nav("Histórico"); else await clicar("Ver histórico");
  await ate(`document.querySelector('h1')?.textContent.trim() === 'Histórico' && !document.body.innerText.includes('Carregando')`, 30000, "tela Historico");
  await dorme(500);
  conferir("sem aviso sobre o disco D:", process.env.QA_SEM_AVISO_D !== "1" || !(await js(`document.body.innerText`)).includes("disco D:"), "");
}
const tela = () => js(`({
  itens: [...document.querySelectorAll('ul.registros > li')].map(li => ({ quando: li.querySelector('.nome').textContent.trim(), texto: li.innerText })),
  alertas: [...document.querySelectorAll('[role=alert]')].map(a => a.innerText),
  mais: !!${botao("Carregar mais")},
  texto: document.body.innerText,
})`);
const liberado = (t) => {
  const m = t.match(/Liberado de verdade:\s*([\d.,]+)\s*(\S+)/);
  if (!m) return null;
  const v = Number(m[1].replace(/\./g, "").replace(",", "."));
  return v * ({ B: 1, KB: 1e3, MB: 1e6, GB: 1e9 }[m[2]] ?? NaN);
};

async function aviso(ligar) {
  await nav("Aviso semanal");
  const CAIXA = `document.querySelector('input[role=switch]')`;
  await ate(`!!${CAIXA}`, 60000, "tela do aviso");
  await js(`if (${CAIXA}.checked !== ${ligar}) ${CAIXA}.click()`);
  await dorme(300);
  await clicar("Salvar");
  await ate(`!!${botao("Salvar")}`, 60000, "salvar");
  await dorme(1500);
  const t = await js(`document.body.innerText`);
  const alertas = await js(`[...document.querySelectorAll('[role=alert]')].map(a => a.innerText)`);
  const proxima = t.match(/Próxima verificação:\s*([^\n]+)/)?.[1] ?? "";
  conferir(`aviso ${ligar ? "ligado" : "desligado"} pela tela`, alertas.length === 0 && (proxima === "nenhuma") !== ligar && proxima !== "",
    `proxima=${proxima} alertas=${alertas.join(";") || "nenhum"}`);
  await foto(`${process.env.QA_QUEM ?? ""}-aviso-${ligar ? "ligado" : "desligado"}`);
}

try {
  await ate(`!!document.querySelector('h1')`, 60000, "primeira tela");
  if (cenario === "liga" || cenario === "desliga") await aviso(cenario === "liga");
  if (cenario === "zero") {
    const i = await inicio();
    conferir("Inicio sem limpeza", i.includes("Nenhuma limpeza ainda."), i.replace(/\n/g, " / "));
    await foto("zero-inicio");
    for (const via of ["nav", "botao"]) {
      await historico(via);
      const h = await tela();
      conferir(`Historico abre (${via})`, h.texto.includes("Nenhuma limpeza ainda.") && h.alertas.length === 0 && !h.mais && h.itens.length === 0,
        `itens=${h.itens.length} alertas=${h.alertas.join(";") || "nenhum"} botaoMais=${h.mais}`);
      await foto(`zero-historico-${via}`);
      await nav("Início");
    }
  } else if (cenario === "limpeza") {
    await clicar("Analisar o disco");
    await ate(`!!${botao("Limpar selecionados")}`, 600000, "fim da analise");
    await dorme(1000);
    // Deixa marcado so o item da pasta de teste.
    const ajustar = `[...document.querySelectorAll('li[data-item] input[type=checkbox]:not([disabled])')].forEach(c => {
      const quero = c.closest('li[data-item]').dataset.item === 'temporarios_usuario';
      if (c.checked !== quero) c.click(); })`;
    const grupos = await js(`document.querySelectorAll('button.b-grupo').length`);
    for (let g = 0; g < grupos; g++) {
      await js(`document.querySelectorAll('button.b-grupo')[${g}].click()`); await dorme(500);
      await js(ajustar); await dorme(500);
    }
    await js(ajustar);
    await foto("limpeza-lista");
    await clicar("Limpar selecionados");
    await ate(`!!${botao("Apagar o que marquei")} && !document.body.innerText.includes('Calculando')`, 60000, "confirmacao");
    const previa = await js(`[...document.querySelectorAll('.lista-previa > li')].map(li => li.innerText.replace(/\\n/g, ' '))`);
    await foto("limpeza-confirmacao");
    const soTeste = previa.length === 1 && previa[0].includes("Arquivos temporários");
    conferir("confirmacao so com a pasta de teste", soTeste, previa.join(" | "));
    if (!soTeste) throw new Error("parei antes de apagar");
    await clicar("Apagar o que marquei");
    await ate(`!!${botao("Analisar de novo")} && !!document.querySelector('nav')`, 120000, "resultado");
    await dorme(1000);
    const res = await js(`document.body.innerText`);
    console.log("RESULTADO | " + res.replace(/\n+/g, " / "));
    await foto("limpeza-resultado");
    await nav("Início");
  }
  if (cenario === "limpeza" || cenario === "reaberto") {
    // Ao voltar, o bloco mostra o valor antigo ate a leitura nova chegar: espera e registra o tempo.
    const t0 = Date.now();
    await ate(`(${BLOCO})?.innerText.includes('Liberado de verdade')`, 30000, "Inicio atualizar").catch(() => {});
    console.log(`NOTA | ${cenario} | Inicio atualizou em ${Date.now() - t0} ms`);
    const i = await inicio();
    conferir("Inicio mostra a ultima limpeza", (liberado(i) ?? 0) > 2.5e6, i.replace(/\n/g, " / "));
    await foto(`${cenario}-inicio`);
    await historico();
    const h = await tela();
    conferir("Historico com uma limpeza", h.itens.length === 1 && h.alertas.length === 0 && !h.mais && liberado(h.itens[0].texto) === liberado(i),
      `itens=${h.itens.length} alertas=${h.alertas.join(";") || "nenhum"} botaoMais=${h.mais} item=${h.itens[0]?.texto.replace(/\n/g, " / ")}`);
    await foto(`${cenario}-historico`);
  }
  if (cenario === "muitas") {
    const i = await inicio();
    const doInicio = liberado(i);
    await foto(`muitas${n}-inicio`);
    await historico();
    let h = await tela();
    const passos = [h.itens.length];
    conferir("primeira pagina", h.itens.length === Math.min(n, 20) && h.mais === n > 20 && h.alertas.length === 0, `itens=${h.itens.length} botaoMais=${h.mais} alertas=${h.alertas.join(";") || "nenhum"}`);
    await foto(`muitas${n}-pagina1`);
    while (h.mais && passos.length < 10) {
      const antes = h.itens.length;
      await clicar("Carregar mais");
      await ate(`document.querySelectorAll('ul.registros > li').length > ${antes} && !document.body.innerText.includes('Carregando')`, 30000, "proxima pagina");
      await dorme(500);
      h = await tela();
      passos.push(h.itens.length);
    }
    const v = h.itens.map((x) => liberado(x.texto));
    conferir("vai ate a ultima", h.itens.length === n, `contagem por clique: ${passos.join(" > ")}`);
    conferir("sem repetir", new Set(h.itens.map((x) => x.quando)).size === n, `datas diferentes: ${new Set(h.itens.map((x) => x.quando)).size} de ${n}`);
    const dias = h.itens.map((x) => { const [, d, m] = x.quando.match(/^(\d\d)\/(\d\d)/); return Number(m) * 100 + Number(d); });
    conferir("da mais nova para a mais antiga", dias.every((x, k) => k === 0 || x < dias[k - 1]), `primeiro=${h.itens[0].quando} ultimo=${h.itens.at(-1).quando} (${h.itens.at(-1).texto.split("\n")[1]})`);
    conferir("Carregar mais some no fim", !h.mais && h.alertas.length === 0, `botaoMais=${h.mais} alertas=${h.alertas.join(";") || "nenhum"}`);
    conferir("Inicio mostra a mais nova", doInicio !== null && doInicio === v[0] && i.includes(h.itens[0].quando.split(" (")[0]), i.replace(/\n/g, " / "));
    await foto(`muitas${n}-fim`);
  }
} catch (e) {
  conferir("roteiro", false, String(e.message ?? e));
  try { console.log("TELA | " + (await titulo()) + " | " + (await js(`document.body.innerText`)).replace(/\n+/g, " / ").slice(0, 2000)); await foto(`erro-${cenario}${n || ""}`); } catch {}
}
ws.close();
process.exit(falhas ? 1 : 0);
