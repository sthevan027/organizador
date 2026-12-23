//! A parte que fala com o Windows de verdade: o ambiente do ajudante e o
//! lançador que pede a permissão (UAC) no lado do app.
//!
//! Nada aqui roda nos testes automáticos comuns. Os testes que mexem de fato
//! no sistema são `#[ignore]` e só rodam no CI (veja `testes.rs`).

use super::cliente::{Lancador, Lancamento};
use super::{Ambiente, Bases, Falha};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject, INFINITE,
};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

const SEM_JANELA: u32 = 0x0800_0000; // CREATE_NO_WINDOW
/// A limpeza de componentes é lenta de verdade; passou disto, algo travou.
const PRAZO_DISM: Duration = Duration::from_secs(2 * 60 * 60);
const PRAZO_POWERCFG: Duration = Duration::from_secs(60);
/// O usuário tem este tempo para responder ao pedido de permissão.
const ERRO_CANCELADO_PELO_USUARIO: u32 = 1223;

fn texto_largo(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

// ---------------------------------------------------------------------------
// Lado do ajudante
// ---------------------------------------------------------------------------

/// O Windows de verdade.
pub struct AmbienteReal;

impl AmbienteReal {
    fn raiz_do_windows() -> Option<PathBuf> {
        let mut buf = [0u16; 260];
        // SAFETY: o buffer é nosso e tem o tamanho informado.
        let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }

    fn programa_do_sistema(nome: &str) -> Option<PathBuf> {
        Some(Self::raiz_do_windows()?.join("System32").join(nome))
    }
}

/// O que fazer quando o prazo acaba e o programa ainda roda.
#[derive(Clone, Copy, PartialEq, Eq)]
enum NoPrazo {
    /// Encerra o programa (seguro para o `powercfg`, que é instantâneo).
    Encerrar,
    /// Só para de esperar e deixa o programa terminar sozinho. É o caso do
    /// DISM: matar o `Dism.exe` no meio do `StartComponentCleanup` pode
    /// deixar o serviço de componentes do Windows pela metade.
    DeixarTerminar,
}

/// Roda o programa, sem janela e sem shell, com prazo. `Ok` só com saída 0
/// (ou 3010, "feito, falta reiniciar"). Passado o prazo devolve `Falha`; o que
/// acontece com o programa depende de `no_prazo`.
fn rodar_com_prazo(
    programa: &Path,
    args: &[&str],
    prazo: Duration,
    no_prazo: NoPrazo,
) -> Result<(), Falha> {
    let mut filho = Command::new(programa)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(SEM_JANELA)
        .spawn()
        .map_err(|_| Falha)?;
    let inicio = Instant::now();
    loop {
        match filho.try_wait() {
            Ok(Some(st)) => {
                return match st.code() {
                    Some(0) | Some(3010) => Ok(()),
                    _ => Err(Falha),
                }
            }
            Ok(None) => {}
            Err(_) => return Err(Falha),
        }
        if inicio.elapsed() > prazo {
            if no_prazo == NoPrazo::Encerrar {
                let _ = filho.kill();
                let _ = filho.wait();
            }
            return Err(Falha);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// O processo está com administrador? `None` quando o Windows não informa.
pub fn elevacao() -> Option<bool> {
    // SAFETY: o token é aberto, lido e fechado aqui mesmo.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut info = TOKEN_ELEVATION::default();
        let mut devolvido = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::addr_of_mut!(info).cast()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut devolvido,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok.then_some(info.TokenIsElevated != 0)
    }
}

impl Ambiente for AmbienteReal {
    fn elevado(&self) -> bool {
        elevacao() == Some(true)
    }

    fn bases(&self) -> Bases {
        let windows = Self::raiz_do_windows().unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        // A raiz do disco do Windows: `C:\`.
        let mut disco = PathBuf::new();
        for c in windows.components().take(2) {
            disco.push(c.as_os_str());
        }
        Bases { windows, disco }
    }

    fn agora(&self) -> SystemTime {
        SystemTime::now()
    }

    fn espaco_livre(&self) -> Option<u64> {
        let disco = texto_largo(&self.bases().disco);
        let mut livre = 0u64;
        // SAFETY: `disco` termina em zero e `livre` é nosso.
        unsafe { GetDiskFreeSpaceExW(PCWSTR(disco.as_ptr()), Some(&mut livre), None, None) }
            .ok()
            .map(|()| livre)
    }

    fn tamanho_da_hibernacao(&self) -> Option<u64> {
        std::fs::metadata(self.bases().disco.join("hiberfil.sys"))
            .ok()
            .map(|m| m.len())
    }

    fn limpar_componentes(&self) -> Result<(), Falha> {
        // Só a ferramenta oficial, sem `/ResetBase`: esta limpeza não tem volta.
        let dism = Self::programa_do_sistema("Dism.exe").ok_or(Falha)?;
        rodar_com_prazo(
            &dism,
            &["/Online", "/Cleanup-Image", "/StartComponentCleanup"],
            PRAZO_DISM,
            NoPrazo::DeixarTerminar,
        )
    }

    fn hibernacao(&self, ligar: bool) -> Result<(), Falha> {
        let powercfg = Self::programa_do_sistema("powercfg.exe").ok_or(Falha)?;
        rodar_com_prazo(
            &powercfg,
            &["/hibernate", if ligar { "on" } else { "off" }],
            PRAZO_POWERCFG,
            NoPrazo::Encerrar,
        )
    }
}

// ---------------------------------------------------------------------------
// Lado do app
// ---------------------------------------------------------------------------

/// Abre o ajudante com o pedido de permissão do Windows (UAC) e espera ele
/// terminar. O ajudante não fica aberto depois.
pub struct LancadorUac;

impl Lancador for LancadorUac {
    fn rodar_elevado(&self, programa: &Path, acao: &str) -> Result<u32, Lancamento> {
        let verbo = texto_largo(Path::new("runas"));
        let arquivo = texto_largo(programa);
        let args = texto_largo(Path::new(&format!("--acao {acao}")));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verbo.as_ptr()),
            lpFile: PCWSTR(arquivo.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        // SAFETY: os textos vivem até o fim da chamada; o processo devolvido é
        // esperado e fechado logo abaixo.
        unsafe {
            if ShellExecuteExW(&mut info).is_err() {
                return Err(if GetLastError().0 == ERRO_CANCELADO_PELO_USUARIO {
                    Lancamento::Negado
                } else {
                    Lancamento::Falhou
                });
            }
            let processo = info.hProcess;
            if processo.is_invalid() {
                return Err(Lancamento::SemResposta);
            }
            let espera = WaitForSingleObject(processo, INFINITE);
            let mut codigo = 0u32;
            let lido = GetExitCodeProcess(processo, &mut codigo).is_ok();
            let _ = CloseHandle(processo);
            if espera != WAIT_OBJECT_0 || !lido {
                return Err(Lancamento::SemResposta);
            }
            Ok(codigo)
        }
    }
}
