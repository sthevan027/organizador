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
        let var = |nome: &str| -> Result<PathBuf, ErroRaizes> {
            match std::env::var_os(nome) {
                Some(v) if !v.is_empty() => Ok(PathBuf::from(v)),
                _ => Err(ErroRaizes::BaseIndisponivel),
            }
        };
        let mut disco = var("SystemDrive")?.into_os_string();
        disco.push("\\");
        // É esta lista que diz onde o ajudante com administrador é confiável:
        // vem do Windows (pastas conhecidas), não de variável de ambiente, que
        // o processo que abriu o app poderia ter mudado.
        let program_files = pastas_de_programas();
        Ok(Self {
            usuario: var("USERPROFILE")?,
            local_appdata: var("LOCALAPPDATA")?,
            appdata: var("APPDATA")?,
            windows: var("SystemRoot")?,
            program_data: var("ProgramData")?,
            disco: PathBuf::from(disco),
            program_files,
        })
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

/// `Program Files` e `Program Files (x86)`, como o Windows os conhece.
#[cfg(windows)]
pub(super) fn pastas_de_programas() -> Vec<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };
    let mut pastas: Vec<PathBuf> = Vec::new();
    for id in [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86] {
        // SAFETY: `id` vive durante a chamada; o texto devolvido é lido e
        // liberado uma vez com `CoTaskMemFree`, como manda o Windows.
        unsafe {
            if let Ok(texto) = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) {
                let p = PathBuf::from(texto.to_string().unwrap_or_default());
                CoTaskMemFree(Some(texto.0 as *const std::ffi::c_void));
                if p.is_absolute() && !pastas.contains(&p) {
                    pastas.push(p);
                }
            }
        }
    }
    pastas
}

/// `%LOCALAPPDATA%\Programs` (instalações só do usuário), como o Windows a
/// conhece.
#[cfg(windows)]
pub(super) fn programas_do_usuario() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_UserProgramFiles, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };
    // SAFETY: como em `pastas_de_programas`.
    unsafe {
        let texto = SHGetKnownFolderPath(&FOLDERID_UserProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let p = PathBuf::from(texto.to_string().unwrap_or_default());
        CoTaskMemFree(Some(texto.0 as *const std::ffi::c_void));
        p.is_absolute().then_some(p)
    }
}

/// Fora do Windows (só compila, não roda): sem pastas confiáveis.
#[cfg(not(windows))]
fn pastas_de_programas() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(all(test, windows))]
mod testes_windows {
    use super::*;

    #[test]
    fn program_files_vem_do_windows_e_existe() {
        let pastas = pastas_de_programas();
        assert!(!pastas.is_empty(), "o Windows sempre tem Program Files");
        for p in &pastas {
            assert!(p.is_absolute() && p.is_dir(), "{p:?}");
        }
    }
}
