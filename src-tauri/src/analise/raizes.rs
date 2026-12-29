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
    /// O Windows não informou `Program Files`: não dá para saber tudo o que
    /// está instalado.
    pub sem_program_files: bool,
    /// Pasta de programas do usuário, como o Windows a conhece. `None` quando
    /// ele não informa (ela pode nunca ter sido criada).
    pub programas_do_usuario: Option<PathBuf>,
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
            sem_program_files: false,
            programas_do_usuario: None,
        })
    }

    pub fn temp_usuario(&self) -> PathBuf {
        self.local_appdata.join("Temp")
    }

    /// Das três pastas do usuário, as que o motor não usa: há no caminho (da
    /// pasta do usuário até ela) um atalho que não leva a uma pasta de mesmo
    /// nome num disco deste computador. Um perfil movido de disco continua
    /// valendo; um atalho para a raiz de um disco, outra pasta ou a rede, não.
    pub(crate) fn bases_recusadas(&self) -> Vec<&PathBuf> {
        [&self.usuario, &self.local_appdata, &self.appdata]
            .into_iter()
            .filter(|base| {
                !base
                    .ancestors()
                    .filter(|p| p == &base.as_path() || p.starts_with(&self.usuario))
                    .all(atalho_aceito)
            })
            .collect()
    }
}

/// Não é atalho, ou é um que só muda a pasta de disco ou de lugar.
#[cfg(windows)]
fn atalho_aceito(pasta: &std::path::Path) -> bool {
    let e_atalho = match std::fs::symlink_metadata(pasta) {
        Ok(m) => super::varredura::eh_atalho(&m),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        // Não deu para saber: não usa a pasta.
        Err(_) => return false,
    };
    !e_atalho
        || std::fs::canonicalize(pasta).is_ok_and(|destino| {
            super::sistema::em_disco_local(&destino)
                && destino
                    .file_name()
                    .zip(pasta.file_name())
                    .is_some_and(|(a, b)| {
                        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
                    })
        })
}

#[cfg(not(windows))]
fn atalho_aceito(_pasta: &std::path::Path) -> bool {
    true
}

/// Texto dos parâmetros de teste. Só existe no build de teste.
#[cfg(feature = "raiz-de-teste")]
pub const ARGUMENTO_RAIZ_DE_TESTE: &str = "--raiz-de-teste";
#[cfg(feature = "raiz-de-teste")]
pub const VARIAVEL_RAIZ_DE_TESTE: &str = "VARREBIT_RAIZ_DE_TESTE";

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
    let (program_files, sem_program_files) = programas_do_windows();
    Some(Raizes {
        usuario: pasta_conhecida(&FOLDERID_Profile)?,
        local_appdata: pasta_conhecida(&FOLDERID_LocalAppData)?,
        appdata: pasta_conhecida(&FOLDERID_RoamingAppData)?,
        program_data: pasta_program_data(&disco)?,
        program_files,
        sem_program_files,
        programas_do_usuario: programas_do_usuario(),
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
    programas_do_windows().0
}

#[cfg(windows)]
fn programas_do_windows() -> (Vec<PathBuf>, bool) {
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86};
    juntar_programas(
        pasta_conhecida(&FOLDERID_ProgramFiles),
        pasta_conhecida(&FOLDERID_ProgramFilesX86),
    )
}

/// As pastas informadas, sem repetir, e se faltou a principal. A x86 pode não
/// existir.
#[cfg(windows)]
fn juntar_programas(principal: Option<PathBuf>, x86: Option<PathBuf>) -> (Vec<PathBuf>, bool) {
    let sem_principal = principal.is_none();
    let mut pastas: Vec<PathBuf> = principal.into_iter().collect();
    pastas.extend(x86.filter(|p| !pastas.contains(p)));
    (pastas, sem_principal)
}

/// A pasta que o Windows informa para os nomes de variável mais comuns no PATH
/// (sem diferenciar maiúsculas). `None` para os outros.
#[cfg(windows)]
pub(super) fn pasta_da_variavel(nome: &str) -> Option<PathBuf> {
    use windows::Win32::UI::Shell as s;
    let id = match nome.to_ascii_lowercase().as_str() {
        "systemroot" | "windir" => return pasta_do_windows(),
        "systemdrive" => return Some(pasta_do_windows()?.components().take(1).collect()),
        "programdata" | "allusersprofile" => {
            return pasta_program_data(
                &pasta_do_windows()?
                    .components()
                    .take(2)
                    .collect::<PathBuf>(),
            )
        }
        "userprofile" => s::FOLDERID_Profile,
        "localappdata" => s::FOLDERID_LocalAppData,
        "appdata" => s::FOLDERID_RoamingAppData,
        "programfiles" | "programw6432" => s::FOLDERID_ProgramFiles,
        "programfiles(x86)" => s::FOLDERID_ProgramFilesX86,
        "commonprogramfiles" | "commonprogramw6432" => s::FOLDERID_ProgramFilesCommon,
        "commonprogramfiles(x86)" => s::FOLDERID_ProgramFilesCommonX86,
        _ => return None,
    };
    pasta_conhecida(&id)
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
    fn so_pasta_que_nao_existe_conta_como_sem_atalho() {
        let dir = tempfile::tempdir().unwrap();
        assert!(atalho_aceito(&dir.path().join("nao-existe")));
        // Nome inválido: o Windows recusa a consulta com outro erro.
        assert!(!atalho_aceito(&dir.path().join("a<b")));
    }

    #[test]
    fn as_bases_nao_mudam_com_as_variaveis_de_ambiente() {
        const FILHO: &str = "VARREBIT_TESTE_BASES";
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
    fn so_a_falta_da_pasta_principal_de_programas_conta() {
        let (principal, x86) = (PathBuf::from(r"Z:\Programas"), PathBuf::from(r"Z:\X86"));
        let juntar = juntar_programas;
        assert_eq!(juntar(None, Some(x86.clone())), (vec![x86.clone()], true));
        assert_eq!(
            juntar(Some(principal.clone()), None),
            (vec![principal.clone()], false)
        );
        assert_eq!(
            juntar(Some(principal.clone()), Some(principal.clone())),
            (vec![principal], false)
        );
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
