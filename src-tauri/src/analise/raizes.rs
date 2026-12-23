//! Onde o motor procura. A lista de locais é fixa em `itens.rs`; aqui ficam só
//! as pastas-base do Windows de que ela parte.
//!
//! No app final as bases vêm do Windows. Só em build de teste (`cfg(test)` ou
//! o recurso `raiz-de-teste`) existe uma raiz de teste, e nesse build ela é
//! obrigatória: sem ela o motor não começa.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raizes {
    /// Pasta do usuário (`C:\Users\<nome>`).
    pub usuario: PathBuf,
    /// `AppData\Local`.
    pub local_appdata: PathBuf,
    /// `AppData\Roaming`.
    pub appdata: PathBuf,
    /// `C:\Windows`.
    pub windows: PathBuf,
    pub program_data: PathBuf,
    /// Raiz do disco do sistema (`C:\`): Lixeira e hibernação.
    pub disco: PathBuf,
    /// `Program Files` e `Program Files (x86)`.
    pub program_files: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErroRaizes {
    /// O Windows não informou alguma pasta-base.
    BaseIndisponivel,
    /// Build de teste sem raiz de teste.
    #[cfg(feature = "raiz-de-teste")]
    RaizDeTesteAusente,
    /// A raiz de teste não existe ou não é pasta.
    #[cfg(any(test, feature = "raiz-de-teste"))]
    RaizDeTesteInvalida,
}

impl Raizes {
    /// Bases do Windows do usuário que está rodando o app.
    pub fn reais() -> Result<Self, ErroRaizes> {
        // Tudo vem do Windows (pastas conhecidas), não de variável de ambiente,
        // que o processo que abriu o app poderia ter mudado.
        bases_do_windows().ok_or(ErroRaizes::BaseIndisponivel)
    }

    /// Mesma forma das pastas reais, tudo dentro de `raiz`.
    #[cfg(any(test, feature = "raiz-de-teste"))]
    pub fn de_teste(raiz: &std::path::Path) -> Result<Self, ErroRaizes> {
        if !raiz.is_dir() {
            return Err(ErroRaizes::RaizDeTesteInvalida);
        }
        let usuario = raiz.join("usuario");
        Ok(Self {
            local_appdata: usuario.join("AppData").join("Local"),
            appdata: usuario.join("AppData").join("Roaming"),
            usuario,
            windows: raiz.join("Windows"),
            program_data: raiz.join("ProgramData"),
            disco: raiz.to_path_buf(),
            program_files: vec![raiz.join("Program Files")],
        })
    }

    pub fn temp_usuario(&self) -> PathBuf {
        self.local_appdata.join("Temp")
    }
}

/// Texto dos parâmetros de teste. Só existe no build de teste.
#[cfg(feature = "raiz-de-teste")]
pub const ARGUMENTO_RAIZ_DE_TESTE: &str = "--raiz-de-teste";
#[cfg(feature = "raiz-de-teste")]
pub const VARIAVEL_RAIZ_DE_TESTE: &str = "ORGANIZADOR_RAIZ_DE_TESTE";

/// Decide as raízes a partir dos argumentos e da variável de ambiente.
///
/// - Build de teste (`raiz-de-teste`): a raiz de teste é obrigatória. O
///   argumento vence a variável. Sem nenhum dos dois, ou com pasta que não
///   existe, devolve erro e quem chamou aborta.
/// - App final: ignora argumentos e variável. Sempre as pastas reais.
#[cfg(feature = "raiz-de-teste")]
pub fn raizes_do_ambiente<I>(args: I, variavel: Option<String>) -> Result<Raizes, ErroRaizes>
where
    I: IntoIterator<Item = String>,
{
    let mut args = args.into_iter();
    let mut pasta: Option<String> = None;
    while let Some(a) = args.next() {
        if a == ARGUMENTO_RAIZ_DE_TESTE {
            pasta = args.next();
            break;
        }
    }
    let pasta = pasta
        .or(variavel)
        .filter(|p| !p.is_empty())
        .ok_or(ErroRaizes::RaizDeTesteAusente)?;
    Raizes::de_teste(std::path::Path::new(&pasta))
}

/// Raízes do processo atual. Veja [`raizes_do_ambiente`].
#[cfg(feature = "raiz-de-teste")]
pub fn raizes_do_processo() -> Result<Raizes, ErroRaizes> {
    raizes_do_ambiente(
        std::env::args().skip(1),
        std::env::var(VARIAVEL_RAIZ_DE_TESTE).ok(),
    )
}

/// Raízes do processo atual. No app final: só as pastas reais.
#[cfg(not(feature = "raiz-de-teste"))]
pub fn raizes_do_processo() -> Result<Raizes, ErroRaizes> {
    Raizes::reais()
}

/// A pasta do Windows, informada pelo próprio Windows.
#[cfg(windows)]
pub(crate) fn pasta_do_windows() -> Option<PathBuf> {
    use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY: o buffer é nosso e tem o tamanho informado.
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

#[cfg(not(windows))]
pub(crate) fn pasta_do_windows() -> Option<PathBuf> {
    None
}

/// Uma pasta conhecida do usuário atual, como o Windows a conhece.
///
/// Vai com o token do processo: sem ele, o Windows monta essas pastas a partir
/// das variáveis de ambiente.
#[cfg(windows)]
fn pasta_conhecida(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{TOKEN_IMPERSONATE, TOKEN_QUERY};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::Win32::UI::Shell::{SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    // SAFETY: o token é aberto e fechado aqui; `id` vive durante a chamada; o
    // texto devolvido é lido e liberado uma vez com `CoTaskMemFree`.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY | TOKEN_IMPERSONATE,
            &mut token,
        )
        .ok()?;
        let texto = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, Some(token));
        let _ = CloseHandle(token);
        let texto = texto.ok()?;
        let p = PathBuf::from(texto.to_string().unwrap_or_default());
        CoTaskMemFree(Some(texto.0 as *const std::ffi::c_void));
        p.is_absolute().then_some(p)
    }
}

#[cfg(windows)]
fn bases_do_windows() -> Option<Raizes> {
    use windows::Win32::UI::Shell::{
        FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData,
    };
    let windows = pasta_do_windows()?;
    // A raiz do disco do Windows: `C:\`.
    let disco: PathBuf = windows.components().take(2).collect();
    Some(Raizes {
        usuario: pasta_conhecida(&FOLDERID_Profile)?,
        local_appdata: pasta_conhecida(&FOLDERID_LocalAppData)?,
        appdata: pasta_conhecida(&FOLDERID_RoamingAppData)?,
        program_data: pasta_program_data(&disco)?,
        program_files: pastas_de_programas(),
        windows,
        disco,
    })
}

/// `ProgramData`, lida do registro do Windows (só administrador escreve lá).
/// Para ela, `SHGetKnownFolderPath` usa a variável `SystemDrive` do processo,
/// mesmo com o token.
#[cfg(windows)]
fn pasta_program_data(disco: &std::path::Path) -> Option<PathBuf> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    let valor: String = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .ok()?
        .get_value("ProgramData")
        .ok()?;
    let pasta = match valor.split_once('\\') {
        Some((inicio, resto)) if inicio.eq_ignore_ascii_case("%SystemDrive%") => disco.join(resto),
        _ => PathBuf::from(&valor),
    };
    // Outra variável no valor: não há como resolver sem o ambiente.
    (pasta.is_absolute() && !pasta.to_string_lossy().contains('%')).then_some(pasta)
}

/// Fora do Windows (só compila, não roda): sem pastas confiáveis.
#[cfg(not(windows))]
fn bases_do_windows() -> Option<Raizes> {
    None
}

/// `Program Files` e `Program Files (x86)`, como o Windows os conhece.
#[cfg(windows)]
pub(super) fn pastas_de_programas() -> Vec<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86};
    let mut pastas: Vec<PathBuf> = Vec::new();
    for id in [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86] {
        if let Some(p) = pasta_conhecida(&id).filter(|p| !pastas.contains(p)) {
            pastas.push(p);
        }
    }
    pastas
}

/// `%LOCALAPPDATA%\Programs` (instalações só do usuário), como o Windows a
/// conhece.
#[cfg(windows)]
pub(super) fn programas_do_usuario() -> Option<PathBuf> {
    pasta_conhecida(&windows::Win32::UI::Shell::FOLDERID_UserProgramFiles)
}

#[cfg(all(test, windows))]
mod testes_windows {
    use super::*;

    #[test]
    fn as_bases_nao_mudam_com_as_variaveis_de_ambiente() {
        const FILHO: &str = "ORGANIZADOR_TESTE_BASES";
        if std::env::var_os(FILHO).is_some() {
            println!("BASES={:?}", Raizes::reais());
            return;
        }
        let esperado = format!("BASES={:?}", Raizes::reais());
        assert!(esperado.starts_with("BASES=Ok("), "{esperado}");
        let mut c = std::process::Command::new(std::env::current_exe().unwrap());
        c.args([
            "--exact",
            "analise::raizes::testes_windows::as_bases_nao_mudam_com_as_variaveis_de_ambiente",
            "--nocapture",
        ])
        .env(FILHO, "1");
        for v in [
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "ProgramData",
            "ALLUSERSPROFILE",
            "SystemRoot",
            "windir",
            "SystemDrive",
        ] {
            c.env(v, r"Z:\outra");
        }
        let saida = String::from_utf8_lossy(&c.output().unwrap().stdout).into_owned();
        assert!(saida.contains(&esperado), "{esperado}\n{saida}");
    }

    #[test]
    fn program_files_vem_do_windows_e_existe() {
        let pastas = pastas_de_programas();
        assert!(!pastas.is_empty(), "o Windows sempre tem Program Files");
        for p in &pastas {
            assert!(p.is_absolute() && p.is_dir(), "{p:?}");
        }
    }
}
