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
        let mut program_files = Vec::new();
        for nome in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(p) = var(nome) {
                program_files.push(p);
            }
        }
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
