# Publicar uma versão

## Uma vez, antes da primeira versão
1. Criar o par de chaves do app (só para ele, com senha) e guardar uma cópia fora do GitHub, criptografada, com a senha em outro lugar.
2. Pôr a chave pública em `plugins.updater.pubkey` no `src-tauri/tauri.conf.json`.
3. No ambiente `release` do GitHub (aprovação obrigatória, só tags `v*`), guardar os segredos:
   - `TAURI_SIGNING_PRIVATE_KEY` e `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: o conteúdo do arquivo da chave privada do passo 1 e a senha dela.
   - `WINDOWS_CERTIFICATE`: o arquivo `.pfx` do certificado `CN=Sthevan.Dev` (com a chave privada) em base64, numa linha só. `WINDOWS_CERTIFICATE_PASSWORD`: a senha do `.pfx`.
4. Manter as regras de proteção das tags `v*`.

## Cada versão
1. Subir a versão igual em `package.json`, `src-tauri/Cargo.toml` e `src-tauri/tauri.conf.json`, e juntar na `main`.
2. Esperar a CI da `main` ficar verde.
3. Criar a tag `vX.Y.Z` nesse commit.
4. Aprovar o job **Assinar**.
5. Conferir o rascunho (setup.exe, .sig, latest.json, SHA256SUMS.txt), instalar e testar.
   A CI já exige que o instalador, o app, o ajudante e o desinstalador estejam assinados
   pelo certificado esperado (impressão digital em `IMPRESSAO_OFICIAL`, no `release.yml`),
   com a cadeia terminando na raiz esperada
   e com carimbo de tempo.
6. Publicar à mão, como release normal (não "pre-release"), para o `latest.json` ser encontrado.

## Se der errado
- Antes de publicar: apagar o rascunho e a tag.
- Depois de publicar: voltar o rascunho tira a versão do `latest`, mas quem já atualizou fica nela. O conserto é publicar uma versão **maior**; nunca repetir um número.

## Raiz do certificado do Windows
O certificado é emitido por uma raiz própria (`CN=Sthevan.Dev Root CA`). A parte pública dela, sem chave, fica em `scripts/publicacao/raiz-sthevan-dev.cer`, e a impressão digital em `IMPRESSAO_RAIZ_OFICIAL`, no `release.yml`. A publicação para se o arquivo faltar, se for de outra raiz ou se a cadeia do arquivo assinado não terminar nela.

## Trocar o certificado do Windows
Guardar o novo `.pfx` nos dois segredos e pôr a impressão digital dele em `IMPRESSAO_OFICIAL`. Se a raiz também mudar, trocar o `.cer` e `IMPRESSAO_RAIZ_OFICIAL`.

## Ensaio
Um PR que mexa no `release.yml`, em `scripts/publicacao/`, na configuração do instalador ou neste arquivo percorre o caminho com chave, raiz e certificados descartáveis, sem criar release.
