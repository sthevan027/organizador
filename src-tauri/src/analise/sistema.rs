//! O que o motor pergunta ao Windows. Atrás de um `trait` para os testes
//! trocarem as respostas (processos abertos, programas instalados).

use super::varredura::sem_prefixo;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Programa {
    pub nome: String,
    /// Tamanho informado pelo próprio programa ao instalar. É estimativa.
    pub tamanho_bytes: Option<u64>,
}

pub trait Sistema: Sync {
    /// Nomes dos programas em execução, em minúsculas (ex.: `chrome.exe`).
    fn processos(&self) -> Vec<String>;
    /// Programas instalados, segundo o Windows.
    fn programas(&self) -> Vec<Programa>;
    /// O Git do projeto ignora `alvo` (pasta dentro de `projeto`)?
    fn git_ignora(&self, projeto: &Path, alvo: &str) -> bool;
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

/// Ignora o Git do projeto? Usa o `git check-ignore`, que só lê.
pub fn git_ignora_real(projeto: &Path, alvo: &str) -> bool {
    let projeto = sem_prefixo(projeto);
    comando(std::ffi::OsStr::new("git"))
        .arg("-C")
        .arg(&projeto)
        .args(["check-ignore", "-q", "--", alvo])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.code() == Some(0))
        .unwrap_or(false)
}

impl Sistema for SistemaReal {
    #[cfg(windows)]
    fn processos(&self) -> Vec<String> {
        let saida = comando(do_sistema("tasklist.exe").as_os_str())
            .args(["/NH", "/FO", "CSV"])
            .stderr(Stdio::null())
            .output();
        let Ok(saida) = saida else { return Vec::new() };
        String::from_utf8_lossy(&saida.stdout)
            .lines()
            .filter_map(|l| l.trim_start_matches('"').split('"').next())
            .map(|n| n.to_lowercase())
            .collect()
    }

    #[cfg(not(windows))]
    fn processos(&self) -> Vec<String> {
        Vec::new()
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
}
