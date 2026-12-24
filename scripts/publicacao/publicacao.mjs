// Conferências da publicação. Só usa o que já vem no Node: nada é instalado.
import { createHash, createPublicKey, verify } from "node:crypto";
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";

const TAG = /^v(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})\.(0|[1-9]\d{0,4})$/;
const NOME = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;

function exigir(ok, mensagem) {
  if (!ok) throw new Error(mensagem);
}
const json = (arquivo) => JSON.parse(readFileSync(arquivo, "utf8"));
const conf = () => json("src-tauri/tauri.conf.json");

export function versaoDaTag(tag) {
  exigir(TAG.test(tag ?? ""), "tag inválida: o formato é vX.Y.Z");
  return tag.slice(1);
}

export function versaoDoApp() {
  const versoes = {
    "package.json": json("package.json").version,
    "Cargo.toml": readFileSync("src-tauri/Cargo.toml", "utf8")
      .split(/^\[/m)
      .find((s) => s.startsWith("package]"))
      ?.match(/^version\s*=\s*"([^"]+)"/m)?.[1],
    "tauri.conf.json": conf().version,
  };
  const [primeira] = Object.values(versoes);
  exigir(
    primeira && Object.values(versoes).every((v) => v === primeira),
    `versões diferentes: ${JSON.stringify(versoes)}`,
  );
  return primeira;
}

// Nomes usados pelos outros jobs, lidos da configuração (mudam com o nome do app).
export function nomes() {
  const versao = versaoDoApp();
  const externo = json("src-tauri/tauri.instalador.conf.json").bundle?.externalBin;
  exigir(externo?.length === 1, "esperado um único externalBin no instalador");
  const saida = {
    versao,
    instalador: `${conf().productName}_${versao}_x64-setup.exe`,
    ajudante: basename(externo[0]),
  };
  for (const [chave, valor] of Object.entries(saida))
    exigir(NOME.test(valor), `${chave} com caractere não aceito`);
  return saida;
}

// O tauri.conf.json e o .sig guardam o arquivo do minisign inteiro em base64.
function linhas(base64) {
  return Buffer.from(base64.trim(), "base64").toString("utf8").split(/\r?\n/);
}
function chavePublica(base64) {
  const bytes = Buffer.from(linhas(base64)[1] ?? "", "base64");
  exigir(bytes.length === 42 && bytes.toString("latin1", 0, 2) === "Ed", "chave pública inválida");
  return { id: bytes.subarray(2, 10), bruta: bytes.subarray(10) };
}

export function chaveDeTeste(publica, lista) {
  const { bruta } = chavePublica(publica);
  return lista
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !l.startsWith("#"))
    .some((l) => chavePublica(l).bruta.equals(bruta));
}

export function conferirAssinatura(dados, assinatura, publica, nomeEsperado, versao) {
  const { id, bruta } = chavePublica(publica);
  const [, linhaSig, comentario = "", linhaGlobal = ""] = linhas(assinatura);
  const sig = Buffer.from(linhaSig ?? "", "base64");
  exigir(sig.length === 74, "arquivo .sig inválido");
  const tipo = sig.toString("latin1", 0, 2);
  exigir(tipo === "ED" || tipo === "Ed", "tipo de assinatura desconhecido");
  exigir(sig.subarray(2, 10).equals(id), "a assinatura é de outra chave");
  const chave = createPublicKey({
    key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), bruta]),
    format: "der",
    type: "spki",
  });
  const mensagem = tipo === "ED" ? createHash("blake2b512").update(dados).digest() : dados;
  exigir(verify(null, mensagem, chave, sig.subarray(10)), "a assinatura não bate com o arquivo");
  const prefixo = "trusted comment: ";
  exigir(comentario.startsWith(prefixo), "arquivo .sig sem comentário assinado");
  const texto = comentario.slice(prefixo.length);
  exigir(
    verify(null, Buffer.concat([sig.subarray(10), Buffer.from(texto)]), chave, Buffer.from(linhaGlobal, "base64")),
    "o comentário do .sig foi alterado",
  );
  const campos = texto.split("\t");
  exigir(campos.includes(`file:${nomeEsperado}`), "o .sig é de um arquivo com outro nome");
  // O app (requireSignedVersion) só aceita a atualização se a versão estiver assinada.
  exigir(campos.includes(`version:${versao}`), "o .sig não assina esta versão");
}

export function manifesto({ versao, repositorio, tag, instalador, assinatura, data }) {
  return {
    version: versao,
    notes: `Versão ${versao}`,
    pub_date: data,
    platforms: {
      "windows-x86_64": {
        signature: assinatura.trim(),
        url: `https://github.com/${repositorio}/releases/download/${tag}/${instalador}`,
      },
    },
  };
}

// Só na publicação de verdade: o que o app precisa ter para receber atualização.
function problemasDoApp() {
  const c = conf();
  const lista = readFileSync(new URL("chaves-de-teste.txt", import.meta.url), "utf8");
  const publica = c.plugins?.updater?.pubkey;
  const problemas = [];
  if (!publica) problemas.push("o app não tem chave pública em plugins.updater.pubkey");
  else if (chaveDeTeste(publica, lista)) problemas.push("a chave pública do app ainda é a de teste");
  if (c.bundle?.windows?.allowDowngrades !== false)
    problemas.push("bundle.windows.allowDowngrades precisa ser false");
  return problemas;
}

function saidas(valores) {
  for (const [chave, valor] of Object.entries(valores)) {
    console.log(`${chave}=${valor}`);
    if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `${chave}=${valor}\n`);
  }
}

function principal([comando]) {
  const env = process.env;
  const real = env.ENSAIO === "false";
  if (comando === "preparar") {
    const n = nomes();
    if (real) exigir(versaoDaTag(env.TAG) === n.versao, `a tag não é a versão do app (${n.versao})`);
    const problemas = problemasDoApp();
    exigir(!real || problemas.length === 0, problemas.join("; "));
    for (const p of problemas) console.log(`::warning::publicação de verdade falharia: ${p}`);
    saidas(n);
    return;
  }
  if (comando === "montar") {
    // PASTA tem o instalador e o .sig; aqui entram o latest.json e os hashes.
    const { PASTA: pasta, INSTALADOR: instalador } = env;
    const versao = versaoDoApp();
    const tag = real ? env.TAG : `v${versao}`;
    if (real) {
      exigir(versaoDaTag(tag) === versao, "a tag não é a versão do app");
      const problemas = problemasDoApp();
      exigir(problemas.length === 0, problemas.join("; "));
    }
    const publica = real ? conf().plugins.updater.pubkey : env.CHAVE_PUBLICA_ENSAIO;
    const assinatura = readFileSync(join(pasta, `${instalador}.sig`), "utf8");
    conferirAssinatura(readFileSync(join(pasta, instalador)), assinatura, publica, instalador, versao);
    const m = manifesto({
      versao,
      repositorio: env.GITHUB_REPOSITORY,
      tag,
      instalador,
      assinatura,
      data: new Date().toISOString(),
    });
    writeFileSync(join(pasta, "latest.json"), `${JSON.stringify(m, null, 2)}\n`);
    const somas = [instalador, `${instalador}.sig`, "latest.json"]
      .map((a) => `${createHash("sha256").update(readFileSync(join(pasta, a))).digest("hex")}  ${a}\n`)
      .join("");
    writeFileSync(join(pasta, "SHA256SUMS.txt"), somas);
    console.log(`assinatura conferida\n${somas}`);
    return;
  }
  throw new Error("comando desconhecido");
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    principal(process.argv.slice(2));
  } catch (erro) {
    console.error(`::error::${erro.message}`);
    process.exit(1);
  }
}
