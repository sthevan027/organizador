// Prova que as conferências recusam o que devem. Roda só no ensaio, depois de "montar".
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { chaveDeTeste, conferirAssinatura, versaoDaTag, versaoDoApp } from "./publicacao.mjs";

const { PASTA, INSTALADOR, CHAVE_PUBLICA_ENSAIO: publica } = process.env;
const dados = readFileSync(join(PASTA, INSTALADOR));
const sig = readFileSync(join(PASTA, `${INSTALADOR}.sig`), "utf8");

const versao = versaoDoApp();
conferirAssinatura(dados, sig, publica, INSTALADOR, versao);

const alterado = Buffer.from(dados);
alterado[alterado.length >> 1] ^= 1;
assert.throws(() => conferirAssinatura(alterado, sig, publica, INSTALADOR, versao), /não bate/);
assert.throws(() => conferirAssinatura(dados, sig, publica, `outro-${INSTALADOR}`, versao), /outro nome/);
assert.throws(() => conferirAssinatura(dados, sig, publica, INSTALADOR, `9${versao}`), /não assina esta versão/);

const texto = Buffer.from(sig.trim(), "base64").toString("utf8").replace("timestamp:", "timestamp:9");
const mexido = Buffer.from(texto).toString("base64");
assert.throws(() => conferirAssinatura(dados, mexido, publica, INSTALADOR, versao), /comentário/);

const doApp = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).plugins?.updater?.pubkey;
if (doApp) assert.throws(() => conferirAssinatura(dados, sig, doApp, INSTALADOR, versao), /outra chave/);

assert.equal(chaveDeTeste(publica, `# comentário\n${publica}\n`), true);
assert.equal(chaveDeTeste(publica, "# vazia\n"), false);

assert.equal(versaoDaTag("v2.0.0"), "2.0.0");
for (const tag of ["", "2.0.0", "v2.0", "v2.0.0-beta.1", "v02.0.0", "v2.0.0\n", "v2.0.0;echo x", "v2.0.0$(id)", "refs/tags/v2.0.0"])
  assert.throws(() => versaoDaTag(tag), /tag inválida/, JSON.stringify(tag));

console.log("ensaio: recusou arquivo alterado, nome e versão trocados, comentário alterado e tags inválidas");
