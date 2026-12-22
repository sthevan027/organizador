//! O que o motor pergunta ao Windows. Atrás de um `trait` para os testes
//! trocarem as respostas (processos abertos, programas instalados).

use super::varredura::sem_prefixo;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
    fn programas(&self) -> Vec<Programa>;
    /// O Git do projeto ignora `alvo` (pasta dentro de `projeto`)?
    fn git_ignora(&self, projeto: &Path, alvo: &str) -> bool;
    /// O Git do projeto versiona algum arquivo dentro de `alvo`? `None` quando
    /// o Git falhou: quem apaga não pode seguir sem a resposta.
    fn git_versionados(&self, projeto: &Path, alvo: &str) -> Option<bool>;
    /// Pastas do PATH (do usuário e da máquina). `None` se não deu para ler:
    /// quem depende disso deve, na dúvida, não listar nada.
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
fn do_sistema(nome: &str) -> std::path::PathBuf {
    let base = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Path::new(&base).join("System32").join(nome)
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
        .filter(|base| base.is_absolute())
        .flat_map(|base| {
            ["mingw64", "ucrt64", "clangarm64", "mingw32"]
                .map(|ambiente| base.join(ambiente).join("bin").join("git.exe"))
        })
        .find(|git| git.is_file())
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

/// Espera o processo até o prazo. Devolve o código de saída e se algo saiu na
/// saída padrão. A saída é lida à parte, para o processo não parar com ela
/// cheia. `None` se não rodou ou passou do prazo (o processo é encerrado).
fn esperar(mut comando: Command, prazo: Duration) -> Option<(Option<i32>, bool)> {
    let fim = Instant::now() + prazo;
    let mut filho = comando.stdout(Stdio::piped()).spawn().ok()?;
    let mut saida = filho.stdout.take()?;
    let (enviar, receber) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = enviar.send(std::io::copy(&mut saida, &mut std::io::sink()));
    });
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
    let resta = fim.saturating_duration_since(Instant::now());
    let lidos = receber
        .recv_timeout(resta.max(Duration::from_secs(1)))
        .ok()?
        .ok()?;
    Some((status.code(), lidos > 0))
}

/// Única porta para o Git: as duas perguntas passam pelas mesmas travas.
///
/// A configuração do projeto é lida pelo Git e não é de confiança. Aqui ficam
/// desligados o monitor de arquivos, os ganchos, a busca de objetos que faltam
/// e todo transporte de rede. Isso fecha os caminhos conhecidos de
/// `check-ignore` e `ls-files`; não isola o Git do resto da configuração.
fn perguntar_ao_git(projeto: &Path, pergunta: &[&str]) -> Option<(Option<i32>, bool)> {
    let mut c = comando(git_confiavel()?.as_os_str());
    c.arg("--no-pager")
        .arg("-C")
        .arg(sem_prefixo(projeto))
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(pergunta)
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "none")
        .env("GIT_OPTIONAL_LOCKS", "0")
        // Herdadas, apontariam o Git para outro repositório.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .stderr(Stdio::null());
    esperar(c, PRAZO_DO_GIT)
}

/// Ignora o Git do projeto? Usa o `git check-ignore`, que só lê. Sem resposta,
/// não.
pub fn git_ignora_real(projeto: &Path, alvo: &str) -> bool {
    matches!(
        perguntar_ao_git(projeto, &["check-ignore", "-q", "--", alvo]),
        Some((Some(0), _))
    )
}

/// Algum arquivo de `alvo` está no índice do Git? Usa `git ls-files`, que só
/// lê. `None` quando o Git não rodou, deu erro ou demorou demais.
pub fn git_versionados_real(projeto: &Path, alvo: &str) -> Option<bool> {
    match perguntar_ao_git(projeto, &["ls-files", "-z", "--", alvo])? {
        (Some(0), saiu) => Some(saiu),
        _ => None,
    }
}

impl Sistema for SistemaReal {
    #[cfg(windows)]
    fn processos(&self) -> Option<Vec<String>> {
        let saida = comando(do_sistema("tasklist.exe").as_os_str())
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
        let powershell = do_sistema("WindowsPowerShell")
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
    fn programas(&self) -> Vec<Programa> {
        use winreg::enums::{
            HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
        };
        use winreg::RegKey;
        const CAMINHO: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        let mut lista: Vec<Programa> = Vec::new();
        let bases = [
            (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY),
            (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY),
            (HKEY_CURRENT_USER, KEY_READ),
        ];
        for (raiz, acesso) in bases {
            let Ok(chave) = RegKey::predef(raiz).open_subkey_with_flags(CAMINHO, acesso) else {
                continue;
            };
            for nome in chave.enum_keys().flatten() {
                let Ok(sub) = chave.open_subkey_with_flags(&nome, KEY_READ) else {
                    continue;
                };
                let Ok(exibicao) = sub.get_value::<String, _>("DisplayName") else {
                    continue;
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
        lista
    }

    #[cfg(not(windows))]
    fn programas(&self) -> Vec<Programa> {
        Vec::new()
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
        let mut texto = String::new();
        // A da máquina precisa existir; a do usuário pode não existir.
        let maquina = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(
                r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
                KEY_READ,
            )
            .ok()?
            .get_value::<String, _>("Path")
            .ok()?;
        texto.push_str(&maquina);
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Environment", KEY_READ) {
            Ok(k) => match k.get_value::<String, _>("Path") {
                Ok(u) => {
                    texto.push(';');
                    texto.push_str(&u);
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return None,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return None,
        }
        // O PATH do próprio processo também vale (pode ter mais pastas).
        if let Some(p) = std::env::var_os("PATH") {
            texto.push(';');
            texto.push_str(&p.to_string_lossy());
        }
        Some(
            texto
                .split(';')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(|t| PathBuf::from(expandir_variaveis(t.trim_matches('"'))))
                .collect(),
        )
    }

    #[cfg(not(windows))]
    fn pastas_do_path(&self) -> Option<Vec<PathBuf>> {
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect())
    }
}

/// Troca `%NOME%` pelo valor da variável de ambiente (as que não existem ficam
/// como estão).
#[cfg(windows)]
fn expandir_variaveis(t: &str) -> String {
    let mut saida = String::new();
    let mut resto = t;
    while let Some(i) = resto.find('%') {
        saida.push_str(&resto[..i]);
        let depois = &resto[i + 1..];
        match depois.find('%') {
            Some(j) => {
                let nome = &depois[..j];
                match std::env::var(nome) {
                    Ok(v) if !nome.is_empty() => saida.push_str(&v),
                    _ => {
                        saida.push('%');
                        saida.push_str(nome);
                        saida.push('%');
                    }
                }
                resto = &depois[j + 1..];
            }
            None => {
                saida.push('%');
                resto = depois;
            }
        }
    }
    saida.push_str(resto);
    saida
}

#[cfg(all(test, windows))]
mod testes_do_prazo {
    use super::*;

    fn cmd(linha: &[&str]) -> Command {
        let mut c = comando(do_sistema("cmd.exe").as_os_str());
        c.arg("/c").args(linha).stderr(Stdio::null());
        c
    }

    #[test]
    fn passou_do_prazo_nao_ha_resposta() {
        let mut demorado = comando(do_sistema("ping.exe").as_os_str());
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
            Some((Some(0), true))
        );
        assert_eq!(
            esperar(cmd(&["exit 1"]), PRAZO_DO_GIT),
            Some((Some(1), false))
        );
    }

    #[test]
    fn git_vem_de_instalacao_conhecida() {
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            let git = git_confiavel().expect("a CI tem Git");
            assert!(git.is_absolute() && git.is_file(), "{git:?}");
        }
    }
}
