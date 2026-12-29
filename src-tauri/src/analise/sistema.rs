//! O que o motor pergunta ao Windows. Atrás de um `trait` para os testes
//! trocarem as respostas (processos abertos, programas instalados).

use super::varredura::{caminho_longo, eh_atalho, sem_prefixo};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programa {
    pub nome: String,
    /// Tamanho informado pelo próprio programa ao instalar. É estimativa.
    pub tamanho_bytes: Option<u64>,
}

pub trait Sistema: Sync {
    /// Nomes dos programas em execução, em minúsculas (ex.: `chrome.exe`).
    /// `None` quando não deu para listar: nunca vale como "nada aberto".
    fn processos(&self) -> Option<Vec<String>>;
    /// Onde ficam os arquivos dos programas em execução (o que o Windows
    /// informa; processo protegido não informa). `None` quando não deu para
    /// listar.
    fn caminhos_de_processos(&self) -> Option<Vec<PathBuf>>;
    /// Programas instalados, segundo o Windows.
    /// Programas instalados e se a lista está completa (`false` se alguma
    /// parte dela não pôde ser lida).
    fn programas(&self) -> (Vec<Programa>, bool);
    /// O Git do projeto ignora `alvo` (pasta dentro de `projeto`)?
    fn git_ignora(&self, projeto: &Path, alvo: &str) -> bool;
    /// O Git do projeto versiona algum arquivo dentro de `alvo`? `None` quando
    /// o Git falhou: quem apaga não pode seguir sem a resposta.
    fn git_versionados(&self, projeto: &Path, alvo: &str) -> Option<bool>;
    /// Pastas do PATH (do usuário e da máquina). `None` se não deu para ler ou
    /// se há um `%NOME%` sem valor conhecido: quem depende disso deve, na
    /// dúvida, não listar nada.
    fn pastas_do_path(&self) -> Option<Vec<PathBuf>>;
}

pub struct SistemaReal;

#[cfg(windows)]
const SEM_JANELA: u32 = 0x0800_0000;

fn comando(programa: &std::ffi::OsStr) -> Command {
    let mut c = Command::new(programa);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(SEM_JANELA);
    }
    c
}

/// `C:\Windows\System32\<nome>`, sem depender do PATH.
#[cfg(windows)]
fn do_sistema(nome: &str) -> Option<std::path::PathBuf> {
    Some(
        super::raizes::pasta_do_windows()?
            .join("System32")
            .join(nome),
    )
}

/// Prazo de cada pergunta ao Git.
const PRAZO_DO_GIT: Duration = Duration::from_secs(20);

/// O `git.exe` do Git para Windows, só por caminho completo e de instalação
/// conhecida: nunca pelo nome nem pelo PATH. Usa o programa de verdade, não o
/// atalho de `cmd\\`, para o prazo encerrar o processo certo.
#[cfg(windows)]
fn git_confiavel() -> Option<PathBuf> {
    use winreg::enums::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    };
    use winreg::RegKey;
    let registradas = [
        (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
        (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
        (HKEY_CURRENT_USER, KEY_READ),
    ]
    .into_iter()
    .filter_map(|(raiz, acesso)| {
        RegKey::predef(raiz)
            .open_subkey_with_flags(r"SOFTWARE\GitForWindows", acesso)
            .and_then(|k| k.get_value::<String, _>("InstallPath"))
            .ok()
            .map(PathBuf::from)
    });
    let padrao = super::raizes::pastas_de_programas()
        .into_iter()
        .chain(super::raizes::programas_do_usuario())
        .map(|p| p.join("Git"));
    registradas
        .chain(padrao)
        // Antes de olhar o arquivo: caminho de rede nem é aberto.
        .filter(|base| base.is_absolute() && em_disco_local(base))
        .flat_map(|base| {
            ["mingw64", "ucrt64", "clangarm64", "mingw32"]
                .map(|ambiente| base.join(ambiente).join("bin").join("git.exe"))
        })
        .find(|git| git.is_file())
}

/// Caminho em disco deste computador: com letra de unidade, e a unidade não é
/// um mapeamento de rede.
#[cfg(windows)]
pub(super) fn em_disco_local(caminho: &Path) -> bool {
    use std::path::{Component, Prefix};
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::GetDriveTypeW;
    const UNIDADE_DE_REDE: u32 = 4;
    let Some(Component::Prefix(prefixo)) = caminho.components().next() else {
        return false;
    };
    let (Prefix::Disk(letra) | Prefix::VerbatimDisk(letra)) = prefixo.kind() else {
        return false;
    };
    let unidade = HSTRING::from(format!("{}:\\", letra as char));
    // SAFETY: `unidade` é um texto válido e terminado em zero.
    unsafe { GetDriveTypeW(&unidade) != UNIDADE_DE_REDE }
}

#[cfg(not(windows))]
fn git_confiavel() -> Option<PathBuf> {
    [
        "/usr/bin/git",
        "/usr/local/bin/git",
        "/opt/homebrew/bin/git",
    ]
    .into_iter()
    .map(PathBuf::from)
    .find(|git| git.is_file())
}

/// O que um comando devolveu, sem o conteúdo.
#[derive(Debug, PartialEq)]
struct Resposta {
    codigo: Option<i32>,
    /// Escreveu na saída normal.
    saiu: bool,
    /// Escreveu na saída de erro.
    reclamou: bool,
}

/// Espera o processo até o prazo. Devolve o código de saída e se algo saiu em
/// cada saída. As saídas são lidas à parte, para o processo não parar com elas
/// cheias. `None` se não rodou ou passou do prazo (o processo é encerrado).
fn esperar(mut comando: Command, prazo: Duration) -> Option<Resposta> {
    let fim = Instant::now() + prazo;
    let mut filho = comando
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    // As duas saídas são lidas ao mesmo tempo: nenhuma enche e trava o processo.
    let saida = descartar(filho.stdout.take()?);
    let erro = descartar(filho.stderr.take()?);
    let status = loop {
        match filho.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < fim => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = filho.kill();
                let _ = filho.wait();
                return None;
            }
        }
    };
    let lidos = |de: mpsc::Receiver<std::io::Result<u64>>| {
        let resta = fim.saturating_duration_since(Instant::now());
        de.recv_timeout(resta.max(Duration::from_secs(1)))
            .ok()?
            .ok()
    };
    Some(Resposta {
        codigo: status.code(),
        saiu: lidos(saida)? > 0,
        reclamou: lidos(erro)? > 0,
    })
}

/// Lê tudo em outra linha de execução e devolve só quantos bytes vieram.
fn descartar(mut de: impl std::io::Read + Send + 'static) -> mpsc::Receiver<std::io::Result<u64>> {
    let (enviar, receber) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = enviar.send(std::io::copy(&mut de, &mut std::io::sink()));
    });
    receber
}

/// Raiz do repositório de `projeto`, se der para perguntar sobre `alvo`: o
/// primeiro `.git` subindo as pastas tem que ser uma pasta comum, com o índice
/// num arquivo comum. Não podem ser atalho: os `.gitignore` do caminho e as
/// pastas do projeto até a raiz. Nada aqui segue atalho. `None` é "não sei".
pub(super) fn raiz_do_repositorio(projeto: &Path, alvo: &str) -> Option<PathBuf> {
    // `Some(None)`: não existe. `None`: não deu para saber.
    let olhar = |caminho: PathBuf| match std::fs::symlink_metadata(caminho_longo(&caminho)) {
        Ok(meta) => Some(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    };
    let mut raiz = projeto;
    let git = loop {
        match olhar(raiz.join(".git"))? {
            Some(meta) => break meta,
            None => raiz = raiz.parent()?,
        }
    };
    let comum = |meta: &std::fs::Metadata| meta.is_file() && !eh_atalho(meta);
    if !git.is_dir() || eh_atalho(&git) || !comum(&olhar(raiz.join(".git").join("index"))??) {
        return None;
    }
    if !indice_inteiro(&std::fs::read(caminho_longo(&raiz.join(".git").join("index"))).ok()?) {
        return None;
    }
    for pasta in projeto.ancestors().take_while(|p| *p != raiz) {
        if eh_atalho(&olhar(pasta.to_path_buf())??) {
            return None;
        }
    }
    let pasta_do_alvo = projeto.join(alvo);
    for pasta in pasta_do_alvo.ancestors() {
        if olhar(pasta.join(".gitignore"))?.is_some_and(|meta| !comum(&meta)) {
            return None;
        }
        if pasta == raiz {
            break;
        }
    }
    Some(raiz.to_path_buf())
}

/// O índice termina com a soma SHA-1 do que vem antes; sem bater, é "não sei".
/// Zeros no lugar da soma é o que o Git grava com `index.skipHash`. Nos dois
/// casos as entradas têm de caber.
fn indice_inteiro(indice: &[u8]) -> bool {
    let Some(corte) = indice.len().checked_sub(20) else {
        return false;
    };
    let (conteudo, soma) = indice.split_at(corte);
    (soma == [0; 20] || sha1(conteudo).is_some_and(|s| s == soma))
        && entradas_cabem(conteudo).is_some()
}

/// As entradas que o cabeçalho anuncia, e as extensões depois delas, ocupam o
/// índice exatamente até o fim. Cada nome tem o tamanho que as marcas dizem.
/// Índice dividido (extensão `link`) não é aceito: parte das entradas fica em
/// outro arquivo.
fn entradas_cabem(indice: &[u8]) -> Option<()> {
    let numero = |p: usize| Some(u32::from_be_bytes(indice.get(p..p + 4)?.try_into().ok()?));
    let versao = numero(4)?;
    if !indice.starts_with(b"DIRC") || !(2..=4).contains(&versao) {
        return None;
    }
    let mut p = 12;
    // Versão 4: tamanho do nome anterior.
    let mut anterior = 0usize;
    for _ in 0..numero(8)? {
        // 62 bytes fixos; mais 2 quando a entrada tem marcas extras.
        let fixo = if indice.get(p + 60)? & 0x40 == 0 {
            62
        } else {
            64
        };
        let marcas = u16::from_be_bytes(indice.get(p + 60..p + 62)?.try_into().ok()?);
        let mut nome = p + fixo;
        let mut aproveitado = 0;
        if versao == 4 {
            // Antes do nome, quantos bytes cortar do fim do anterior.
            let mut b = *indice.get(nome)?;
            let mut corte = usize::from(b & 0x7F);
            while b & 0x80 != 0 {
                nome += 1;
                b = *indice.get(nome)?;
                corte = corte.checked_add(1)?.checked_mul(128)? + usize::from(b & 0x7F);
            }
            nome += 1;
            aproveitado = anterior.checked_sub(corte)?;
        }
        let fim = nome + indice.get(nome..)?.iter().position(|&b| b == 0)?;
        anterior = aproveitado + (fim - nome);
        // 12 bits para o tamanho; 0xFFF quer dizer 4095 ou mais.
        if anterior == 0 || anterior.min(0xFFF) != usize::from(marcas & 0xFFF) {
            return None;
        }
        p = if versao == 4 {
            fim + 1
        } else {
            // Completada com zeros até um múltiplo de 8.
            p + (fim - p + 8) / 8 * 8
        };
    }
    while p < indice.len() {
        let assinatura = indice.get(p..p + 4)?;
        if assinatura == [0; 4] || assinatura == b"link" {
            return None;
        }
        p = p
            .checked_add(8)?
            .checked_add(usize::try_from(numero(p + 4)?).ok()?)?;
    }
    (p == indice.len()).then_some(())
}

#[cfg(windows)]
fn sha1(dados: &[u8]) -> Option<[u8; 20]> {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA1_ALG_HANDLE};
    let mut soma = [0; 20];
    // SAFETY: o identificador é uma constante do Windows e os dois buffers vivem
    // durante a chamada.
    unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, dados, &mut soma) }
        .is_ok()
        .then_some(soma)
}

/// Sem como somar fora do Windows: só o índice sem soma é aceito.
#[cfg(not(windows))]
fn sha1(_dados: &[u8]) -> Option<[u8; 20]> {
    None
}

/// Repositório sem nada, criado para uma pergunta e desfeito depois dela.
struct RepositorioVazio(PathBuf);

impl RepositorioVazio {
    /// A pasta tem que ser nova: uma que já exista não é usada.
    fn novo() -> Option<Self> {
        static PROXIMO: AtomicU64 = AtomicU64::new(0);
        let agora = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let pasta = std::env::temp_dir().join(format!(
            "varrebit-git-{}-{}-{}",
            std::process::id(),
            agora.as_nanos(),
            PROXIMO.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&pasta).ok()?;
        let repositorio = RepositorioVazio(pasta);
        std::fs::create_dir(repositorio.0.join("objects")).ok()?;
        std::fs::create_dir(repositorio.0.join("refs")).ok()?;
        std::fs::write(repositorio.0.join("HEAD"), "ref: refs/heads/main\n").ok()?;
        Some(repositorio)
    }
}

impl Drop for RepositorioVazio {
    fn drop(&mut self) {
        // Só a pasta que o `novo` criou, com o que o Git tiver gravado nela. Não
        // segue atalho.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Única porta para o Git: as duas perguntas passam pelas mesmas travas.
///
/// O Git não abre o repositório do projeto: trabalha num repositório vazio do
/// app, e do projeto entram só os arquivos e o índice. Ficam também desligados
/// o monitor de arquivos, os ganchos, a busca de objetos que faltam e todo
/// transporte de rede.
///
/// O Git roda a partir da raiz, e `pergunta` recebe o caminho inteiro (da raiz
/// ao alvo, com barras normais).
fn perguntar_ao_git(
    projeto: &Path,
    alvo: &str,
    pergunta: impl Fn(&str) -> Vec<String>,
) -> Option<Resposta> {
    let git = git_confiavel()?;
    let raiz = raiz_do_repositorio(projeto, alvo)?;
    let vazio = RepositorioVazio::novo()?;
    let mut caminho = projeto
        .strip_prefix(&raiz)
        .ok()?
        .join(alvo)
        .to_str()?
        .to_string();
    if cfg!(windows) {
        caminho = caminho.replace('\\', "/");
    }
    let mut c = comando(git.as_os_str());
    c.arg("--no-pager").arg("-C").arg(sem_prefixo(&raiz)).args([
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
    ]);
    // O `git init` grava isto em cada repositório no Windows.
    if cfg!(windows) {
        c.args(["-c", "core.ignorecase=true"]);
    }
    c.args(pergunta(&caminho));
    // Herdadas, mudariam o que o Git lê.
    for (nome, _) in std::env::vars_os() {
        if nome.to_string_lossy().to_uppercase().starts_with("GIT_") {
            c.env_remove(nome);
        }
    }
    c.env("GIT_DIR", sem_prefixo(&vazio.0))
        .env("GIT_WORK_TREE", sem_prefixo(&raiz))
        .env(
            "GIT_INDEX_FILE",
            sem_prefixo(&raiz.join(".git").join("index")),
        )
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .env("GIT_OPTIONAL_LOCKS", "0");
    esperar(c, PRAZO_DO_GIT)
}

/// Pathspecs que acham `caminho` no índice. No Windows, sem diferenciar
/// maiúsculas. O Git só iguala as letras ASCII: cada trecho com outras letras
/// vira `*`, que pode achar a mais, nunca a menos.
fn no_indice(caminho: &str) -> Vec<String> {
    if !cfg!(windows) {
        return vec![format!(":(literal){caminho}")];
    }
    if caminho.is_ascii() {
        return vec![format!(":(icase,literal){caminho}")];
    }
    let mut padrao = String::new();
    for c in caminho.chars() {
        match c {
            // A barra invertida não serve de escape aqui: no Windows vira `/`.
            '[' => padrao.push_str("[[]"),
            c if c.is_ascii() => padrao.push(c),
            _ if padrao.ends_with('*') => {}
            _ => padrao.push('*'),
        }
    }
    vec![
        format!(":(icase,glob){padrao}"),
        format!(":(icase,glob){padrao}/**"),
    ]
}

/// Ignora o Git do projeto? Usa o `git check-ignore`, que só lê. Sem resposta,
/// não. Com algo versionado dentro, também não: o `check-ignore` compara o índice
/// letra por letra, então quem decide isso é [`git_versionados_real`].
pub fn git_ignora_real(projeto: &Path, alvo: &str) -> bool {
    let pergunta = |caminho: &str| {
        ["check-ignore", "-q", "--", caminho]
            .map(String::from)
            .to_vec()
    };
    perguntar_ao_git(projeto, alvo, pergunta).is_some_and(|r| r.codigo == Some(0))
        && git_versionados_real(projeto, alvo) == Some(false)
}

/// Algum arquivo de `alvo` está no índice do Git? Usa `git ls-files`, que só
/// lê. `None` quando o Git não rodou, deu erro, reclamou de algo ou demorou
/// demais: com reclamação, a lista vazia não vale.
pub fn git_versionados_real(projeto: &Path, alvo: &str) -> Option<bool> {
    let pergunta = |caminho: &str| {
        let mut args = ["ls-files", "-z", "--"].map(String::from).to_vec();
        args.extend(no_indice(caminho));
        args
    };
    let r = perguntar_ao_git(projeto, alvo, pergunta)?;
    (r.codigo == Some(0) && !r.reclamou).then_some(r.saiu)
}

impl Sistema for SistemaReal {
    #[cfg(windows)]
    fn processos(&self) -> Option<Vec<String>> {
        let saida = comando(do_sistema("tasklist.exe")?.as_os_str())
            .args(["/NH", "/FO", "CSV"])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !saida.status.success() {
            return None;
        }
        let lista: Vec<String> = String::from_utf8_lossy(&saida.stdout)
            .lines()
            .filter_map(|l| l.trim_start_matches('"').split('"').next())
            .filter(|n| !n.is_empty())
            .map(|n| n.to_lowercase())
            .collect();
        // Um Windows em funcionamento sempre tem processos: lista vazia é falha.
        if lista.is_empty() {
            None
        } else {
            Some(lista)
        }
    }

    #[cfg(not(windows))]
    fn processos(&self) -> Option<Vec<String>> {
        None
    }

    #[cfg(windows)]
    fn caminhos_de_processos(&self) -> Option<Vec<PathBuf>> {
        let powershell = do_sistema("WindowsPowerShell")?
            .join("v1.0")
            .join("powershell.exe");
        let saida = comando(powershell.as_os_str())
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Get-CimInstance Win32_Process | ForEach-Object { $_.ExecutablePath }",
            ])
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !saida.status.success() {
            return None;
        }
        let lista: Vec<PathBuf> = String::from_utf8_lossy(&saida.stdout)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect();
        if lista.is_empty() {
            None
        } else {
            Some(lista)
        }
    }

    #[cfg(not(windows))]
    fn caminhos_de_processos(&self) -> Option<Vec<PathBuf>> {
        None
    }

    #[cfg(windows)]
    fn programas(&self) -> (Vec<Programa>, bool) {
        use winreg::enums::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        };
        use winreg::RegKey;
        const CAMINHO: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        // Valor de outro tipo (`ERROR_BAD_FILE_TYPE`): não é um nome de programa.
        let sem_nome = |e: &std::io::Error| {
            e.kind() == std::io::ErrorKind::NotFound || e.raw_os_error() == Some(222)
        };
        let mut lista: Vec<Programa> = Vec::new();
        let mut completa = true;
        let bases = [
            (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
            (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
            (HKEY_CURRENT_USER, KEY_READ),
        ];
        for (raiz, acesso) in bases {
            let chave = match RegKey::predef(raiz).open_subkey_with_flags(CAMINHO, acesso) {
                Ok(c) => c,
                Err(e) => {
                    completa &= e.kind() == std::io::ErrorKind::NotFound;
                    continue;
                }
            };
            for nome in chave.enum_keys() {
                let Ok(nome) = nome else {
                    completa = false;
                    break;
                };
                let sub = match chave.open_subkey_with_flags(&nome, KEY_READ) {
                    Ok(s) => s,
                    Err(e) => {
                        completa &= e.kind() == std::io::ErrorKind::NotFound;
                        continue;
                    }
                };
                let exibicao = match sub.get_value::<String, _>("DisplayName") {
                    Ok(n) => n,
                    Err(e) => {
                        completa &= sem_nome(&e);
                        continue;
                    }
                };
                // Atualizações e componentes aparecem aqui, mas não são programas.
                if sub.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1
                    || sub.get_value::<String, _>("ParentKeyName").is_ok()
                    || exibicao.trim().is_empty()
                {
                    continue;
                }
                let tamanho = sub
                    .get_value::<u32, _>("EstimatedSize")
                    .ok()
                    .map(|kib| u64::from(kib) * 1024);
                if !lista.iter().any(|p| p.nome == exibicao) {
                    lista.push(Programa {
                        nome: exibicao,
                        tamanho_bytes: tamanho,
                    });
                }
            }
        }
        (lista, completa)
    }

    #[cfg(not(windows))]
    fn programas(&self) -> (Vec<Programa>, bool) {
        (Vec::new(), true)
    }

    fn git_ignora(&self, projeto: &Path, alvo: &str) -> bool {
        git_ignora_real(projeto, alvo)
    }

    fn git_versionados(&self, projeto: &Path, alvo: &str) -> Option<bool> {
        git_versionados_real(projeto, alvo)
    }

    #[cfg(windows)]
    fn pastas_do_path(&self) -> Option<Vec<PathBuf>> {
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
        use winreg::RegKey;
        // A da máquina precisa existir; a do usuário pode não existir.
        let maquina = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
                KEY_READ,
            )
            .ok()?
            .get_value::<String, _>("Path")
            .ok()?;
        let mut usuario = String::new();
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Environment", KEY_READ) {
            Ok(k) => match k.get_value::<String, _>("Path") {
                Ok(u) => usuario = u,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return None,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        let mut pastas = Vec::new();
        for (texto, do_usuario) in [(maquina, false), (usuario, true)] {
            for t in entradas(&texto) {
                let valor = |nome: &str| variavel_confiavel(nome, do_usuario);
                pastas.push(PathBuf::from(expandir(t, &valor, 0)?));
            }
        }
        // O PATH do próprio processo também vale (pode ter mais pastas). Já vem
        // expandido: entra como está.
        if let Some(p) = std::env::var_os("PATH") {
            pastas.extend(entradas(&p.to_string_lossy()).map(PathBuf::from));
        }
        Some(pastas)
    }

    #[cfg(not(windows))]
    fn pastas_do_path(&self) -> Option<Vec<PathBuf>> {
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect())
    }
}

#[cfg(windows)]
fn entradas(path: &str) -> impl Iterator<Item = &str> {
    path.split(';')
        .map(|t| t.trim().trim_matches('"'))
        .filter(|t| !t.is_empty())
}

#[cfg(windows)]
const DA_PESSOA: [&str; 12] = [
    "USERNAME",
    "USERDOMAIN",
    "USERDOMAIN_ROAMINGPROFILE",
    "USERDNSDOMAIN",
    "LOGONSERVER",
    "SESSIONNAME",
    "CLIENTNAME",
    "HOMEDRIVE",
    "HOMEPATH",
    "HOMESHARE",
    "TEMP",
    "TMP",
];

/// Valor de uma variável usada no PATH do registro. Vem só do Windows: pastas
/// conhecidas e as variáveis gravadas no registro. Nunca do ambiente deste
/// processo, que quem abriu o app pode ter mudado.
#[cfg(windows)]
fn variavel_confiavel(nome: &str, do_usuario: bool) -> Option<String> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    if let Some(p) = super::raizes::pasta_da_variavel(nome) {
        return p.into_os_string().into_string().ok();
    }
    let ler = |raiz, chave| {
        RegKey::predef(raiz)
            .open_subkey_with_flags(chave, KEY_READ)
            .ok()?
            .get_value::<String, _>(nome)
            .ok()
    };
    do_usuario
        .then(|| ler(HKEY_CURRENT_USER, "Environment"))
        .flatten()
        .or_else(|| {
            // Estes mudam com a pessoa ou a sessão: o da máquina não serve.
            if DA_PESSOA.iter().any(|n| nome.eq_ignore_ascii_case(n)) {
                return None;
            }
            ler(
                HKEY_LOCAL_MACHINE,
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            )
        })
}

/// Troca cada `%NOME%` pelo que `valor` informar, inclusive dentro do próprio
/// valor. `None` se algum nome ficar sem resposta: não dá para saber que pasta é.
#[cfg(windows)]
fn expandir(t: &str, valor: &dyn Fn(&str) -> Option<String>, nivel: u8) -> Option<String> {
    let mut saida = String::new();
    let mut resto = t;
    while let Some((antes, depois)) = resto.split_once('%') {
        saida.push_str(antes);
        match depois.split_once('%') {
            Some((nome, sobra)) if !nome.is_empty() => {
                // Um valor que chama a si mesmo não termina.
                if nivel >= 5 {
                    return None;
                }
                saida.push_str(&expandir(&valor(nome)?, valor, nivel + 1)?);
                resto = sobra;
            }
            // `%` solto ou `%%` é parte do nome da pasta.
            _ => {
                saida.push('%');
                resto = depois;
            }
        }
    }
    saida.push_str(resto);
    Some(saida)
}

#[cfg(all(test, windows))]
mod testes_do_path {
    use super::*;

    fn valor(nome: &str) -> Option<String> {
        match nome {
            "BASE" => Some(r"C:\base".into()),
            "DENTRO" => Some(r"%BASE%\dentro".into()),
            "VOLTA" => Some("%VOLTA%".into()),
            _ => None,
        }
    }

    #[test]
    fn expande_o_que_conhece() {
        let e = |t| expandir(t, &valor, 0);
        assert_eq!(e(r"%BASE%\bin").as_deref(), Some(r"C:\base\bin"));
        assert_eq!(e("%DENTRO%").as_deref(), Some(r"C:\base\dentro"));
        assert_eq!(e(r"C:\100%\bin").as_deref(), Some(r"C:\100%\bin"));
    }

    #[test]
    fn sem_resposta_nao_expande() {
        for t in [r"%NAO_EXISTE%\bin", "%VOLTA%", r"%BASE%\%NAO_EXISTE%"] {
            assert_eq!(expandir(t, &valor, 0), None, "{t}");
        }
    }

    #[test]
    fn variavel_da_pessoa_nao_vem_da_maquina() {
        for nome in ["USERNAME", "username", "TEMP", "tmp"] {
            assert_eq!(variavel_confiavel(nome, false), None, "{nome}");
        }
        for nome in ["USERNAME", "username"] {
            let valor = variavel_confiavel(nome, true);
            assert_ne!(valor.as_deref(), Some("SYSTEM"), "{nome}");
        }
        let valor = |nome: &str| variavel_confiavel(nome, false);
        assert_eq!(expandir(r"C:\pastas\%USERNAME%\bin", &valor, 0), None);
    }

    #[test]
    fn variavel_so_do_processo_nao_vale() {
        std::env::set_var("VARREBIT_SO_NO_PROCESSO", r"C:\qualquer");
        assert_eq!(variavel_confiavel("VARREBIT_SO_NO_PROCESSO", true), None);
        for nome in ["SystemRoot", "USERPROFILE", "ProgramFiles", "SystemDrive"] {
            assert!(variavel_confiavel(nome, false).is_some(), "{nome}");
        }
    }
}

#[cfg(all(test, windows))]
mod testes_do_prazo {
    use super::*;

    fn cmd(linha: &[&str]) -> Command {
        let mut c = comando(do_sistema("cmd.exe").unwrap().as_os_str());
        c.arg("/c").args(linha);
        c
    }

    fn resposta(codigo: i32, saiu: bool, reclamou: bool) -> Option<Resposta> {
        Some(Resposta {
            codigo: Some(codigo),
            saiu,
            reclamou,
        })
    }

    #[test]
    fn passou_do_prazo_nao_ha_resposta() {
        let mut demorado = comando(do_sistema("ping.exe").unwrap().as_os_str());
        demorado.args(["-n", "30", "127.0.0.1"]);
        let antes = Instant::now();
        assert_eq!(esperar(demorado, Duration::from_millis(300)), None);
        assert!(antes.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn saida_grande_nao_trava() {
        let muito = cmd(&["for /L %i in (1,1,20000) do @echo linha-de-teste-%i"]);
        assert_eq!(
            esperar(muito, Duration::from_secs(60)),
            resposta(0, true, false)
        );
        let muito_erro = cmd(&["for /L %i in (1,1,20000) do @echo linha-de-teste-%i 1>&2"]);
        assert_eq!(
            esperar(muito_erro, Duration::from_secs(60)),
            resposta(0, false, true)
        );
        assert_eq!(
            esperar(cmd(&["exit 1"]), PRAZO_DO_GIT),
            resposta(1, false, false)
        );
    }

    #[test]
    fn so_disco_local_vale_para_o_git() {
        for fora in [r"\\servidor\pasta\Git", r"\\?\UNC\servidor\pasta", r"Git"] {
            assert!(!em_disco_local(Path::new(fora)), "{fora}");
        }
        assert!(em_disco_local(&std::env::temp_dir()));
    }

    #[test]
    fn git_vem_de_instalacao_conhecida() {
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            let git = git_confiavel().expect("a CI tem Git");
            assert!(git.is_absolute() && git.is_file(), "{git:?}");
        }
    }
}
