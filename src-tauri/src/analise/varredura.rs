//! Leitura de pastas, só leitura. Nunca segue atalho de pasta (junção ou
//! link simbólico) e nunca para por falta de permissão.

use super::limpeza::{dentro, partes};
use crate::contrato::MotivoPulo;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// A pessoa cancelou no meio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelado;

/// Quanto foi achado numa pasta.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Medida {
    pub bytes: u64,
    pub arquivos: u64,
    /// Alguma parte não pôde ser lida: o total é um piso, não uma soma exata.
    pub estimado: bool,
    /// Data mais nova (alteração ou criação) entre os arquivos contados.
    pub ultimo: Option<SystemTime>,
    /// Há uma entrada `.git` (pasta ou arquivo) em algum nível.
    pub tem_git: bool,
}

impl Medida {
    pub fn somar(&mut self, outra: &Medida) {
        self.bytes = self.bytes.saturating_add(outra.bytes);
        self.arquivos = self.arquivos.saturating_add(outra.arquivos);
        self.estimado |= outra.estimado;
        self.tem_git |= outra.tem_git;
        self.ultimo = self.ultimo.max(outra.ultimo);
    }
}

/// Resultado de olhar um local da lista fixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Varrido {
    Inexistente,
    /// O próprio local é um atalho: não entra.
    Atalho,
    /// Não deu para ler o local.
    Negado,
    Medido(Medida),
}

/// O que foi deixado de fora e por quê. Só contagens: nunca nome nem caminho.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pulos {
    pub atalhos: u32,
    pub sem_permissao: u32,
    pub recentes: u64,
    pub nao_eh_de_projeto: u32,
}

impl Pulos {
    pub fn motivos(&self) -> Vec<MotivoPulo> {
        let mut m = Vec::new();
        if self.atalhos > 0 {
            m.push(MotivoPulo::AtalhoParaFora);
        }
        if self.sem_permissao > 0 {
            m.push(MotivoPulo::SemPermissao);
        }
        if self.recentes > 0 {
            m.push(MotivoPulo::Recente);
        }
        if self.nao_eh_de_projeto > 0 {
            m.push(MotivoPulo::NaoEhDeProjeto);
        }
        m
    }
}

pub struct Contexto<'a> {
    pub cancelar: &'a AtomicBool,
    pub agora: SystemTime,
    pub pulos: Pulos,
    /// Pastas em que nada é lido (veja `Raizes::bases_recusadas`).
    pub fora: Vec<PathBuf>,
    passos: u32,
}

impl<'a> Contexto<'a> {
    pub fn novo(cancelar: &'a AtomicBool, agora: SystemTime) -> Self {
        Self {
            cancelar,
            agora,
            pulos: Pulos::default(),
            fora: Vec::new(),
            passos: 0,
        }
    }

    fn esta_fora(&self, caminho: &Path) -> bool {
        partes(caminho).is_some_and(|p| {
            self.fora
                .iter()
                .any(|f| partes(f).is_some_and(|f| dentro(&p, &f, false)))
        })
    }

    pub fn cancelado(&self) -> bool {
        self.cancelar.load(Ordering::Relaxed)
    }

    /// Chamado a cada entrada lida; olha o cancelamento de tempos em tempos.
    pub fn conferir(&mut self) -> Result<(), Cancelado> {
        self.passos = self.passos.wrapping_add(1);
        if self.passos.is_multiple_of(128) && self.cancelado() {
            return Err(Cancelado);
        }
        Ok(())
    }

    pub fn conferir_ja(&self) -> Result<(), Cancelado> {
        if self.cancelado() {
            Err(Cancelado)
        } else {
            Ok(())
        }
    }

    fn negado(&mut self, e: &io::Error) {
        if e.kind() == io::ErrorKind::PermissionDenied {
            self.pulos.sem_permissao += 1;
        }
    }
}

/// Forma do caminho que o Windows aceita com mais de 260 caracteres.
pub fn caminho_longo(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let t = p.as_os_str().to_string_lossy();
        if t.starts_with(r"\\?\") || !p.is_absolute() || t.starts_with(r"\\") {
            return p.to_path_buf();
        }
        PathBuf::from(format!(r"\\?\{}", t.replace('/', "\\")))
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

/// Tira o prefixo `\\?\`, para programas que não o entendem (Git).
pub fn sem_prefixo(p: &Path) -> PathBuf {
    let t = p.as_os_str().to_string_lossy();
    match t.strip_prefix(r"\\?\") {
        Some(resto) => PathBuf::from(resto.to_string()),
        None => p.to_path_buf(),
    }
}

/// Atalho de pasta ou de arquivo: link simbólico, junção ou qualquer ponto de
/// reanálise (inclui arquivos só na nuvem). Nada disso é seguido nem contado.
pub fn eh_atalho(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const PONTO_DE_REANALISE: u32 = 0x400;
        meta.file_type().is_symlink() || meta.file_attributes() & PONTO_DE_REANALISE != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

/// Antigo = nem alterado nem criado dentro do prazo. Sem data, conta como novo.
pub fn eh_antigo(meta: &fs::Metadata, agora: SystemTime, prazo: Duration) -> bool {
    let (Ok(mod_), Ok(cri)) = (meta.modified(), meta.created()) else {
        return false;
    };
    mais_velho_que(mod_.max(cri), agora, prazo)
}

pub fn mais_velho_que(data: SystemTime, agora: SystemTime, prazo: Duration) -> bool {
    agora
        .duration_since(data)
        .map(|d| d >= prazo)
        .unwrap_or(false)
}

fn data_mais_nova(meta: &fs::Metadata) -> Option<SystemTime> {
    match (meta.modified().ok(), meta.created().ok()) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    }
}

/// Mede uma pasta. Com `idade_minima`, só conta arquivo mais velho que isso
/// (arquivo recente fica de fora e não é listado).
pub fn varrer(
    raiz: &Path,
    idade_minima: Option<Duration>,
    ctx: &mut Contexto,
) -> Result<Varrido, Cancelado> {
    ctx.conferir_ja()?;
    if ctx.esta_fora(raiz) {
        ctx.pulos.atalhos += 1;
        return Ok(Varrido::Atalho);
    }
    let raiz = caminho_longo(raiz);
    match fs::symlink_metadata(&raiz) {
        Ok(m) if eh_atalho(&m) => {
            ctx.pulos.atalhos += 1;
            return Ok(Varrido::Atalho);
        }
        Ok(m) if !m.is_dir() => return Ok(Varrido::Inexistente),
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Varrido::Inexistente),
        Err(e) => {
            ctx.negado(&e);
            return Ok(Varrido::Negado);
        }
    }
    if let Err(e) = fs::read_dir(&raiz) {
        ctx.negado(&e);
        return Ok(Varrido::Negado);
    }

    // Na Lixeira, cada usuário tem um `desktop.ini` que o Windows mantém mesmo
    // com ela vazia: não conta como lixo.
    let eh_lixeira = raiz
        .file_name()
        .map(|n| n.eq_ignore_ascii_case("$Recycle.Bin"))
        .unwrap_or(false);
    let mut medida = Medida::default();
    let mut pilha = vec![raiz];
    while let Some(dir) = pilha.pop() {
        ctx.conferir_ja()?;
        let lista = match fs::read_dir(&dir) {
            Ok(l) => l,
            Err(e) => {
                ctx.negado(&e);
                medida.estimado = true;
                continue;
            }
        };
        // Um repositório sem `.git` (bare) tem estes três lado a lado.
        let (mut head, mut objects, mut refs) = (false, false, false);
        for entrada in lista {
            ctx.conferir()?;
            let Ok(entrada) = entrada else {
                medida.estimado = true;
                continue;
            };
            medida.tem_git |= entrada.file_name().eq_ignore_ascii_case(".git");
            let Ok(meta) = entrada.metadata() else {
                medida.estimado = true;
                continue;
            };
            if eh_atalho(&meta) {
                ctx.pulos.atalhos += 1;
                continue;
            }
            let nome = entrada.file_name();
            head |= meta.is_file() && nome.eq_ignore_ascii_case("HEAD");
            objects |= meta.is_dir() && nome.eq_ignore_ascii_case("objects");
            refs |= meta.is_dir() && nome.eq_ignore_ascii_case("refs");
            if meta.is_dir() {
                pilha.push(entrada.path());
            } else if meta.is_file() {
                if eh_lixeira_ini(eh_lixeira, &entrada) {
                    continue;
                }
                if let Some(prazo) = idade_minima {
                    if !eh_antigo(&meta, ctx.agora, prazo) {
                        ctx.pulos.recentes += 1;
                        continue;
                    }
                }
                medida.bytes = medida.bytes.saturating_add(meta.len());
                medida.arquivos += 1;
                medida.ultimo = medida.ultimo.max(data_mais_nova(&meta));
            }
        }
        medida.tem_git |= head && objects && refs;
    }
    Ok(Varrido::Medido(medida))
}

fn eh_lixeira_ini(na_lixeira: bool, entrada: &fs::DirEntry) -> bool {
    na_lixeira && entrada.file_name().eq_ignore_ascii_case("desktop.ini")
}

/// Soma vários locais do mesmo item. `Inexistente` só se nenhum existir.
pub fn varrer_varios(
    locais: &[PathBuf],
    idade_minima: Option<Duration>,
    ctx: &mut Contexto,
) -> Result<Varrido, Cancelado> {
    let mut total: Option<Medida> = None;
    let mut negado = false;
    for l in locais {
        match varrer(l, idade_minima, ctx)? {
            Varrido::Medido(m) => total.get_or_insert_with(Medida::default).somar(&m),
            Varrido::Negado => negado = true,
            Varrido::Inexistente | Varrido::Atalho => {}
        }
    }
    Ok(match (total, negado) {
        (Some(mut m), n) => {
            m.estimado |= n;
            Varrido::Medido(m)
        }
        (None, true) => Varrido::Negado,
        (None, false) => Varrido::Inexistente,
    })
}

/// Pastas filhas (sem seguir atalhos), com a data da última alteração.
pub fn filhos(pasta: &Path, ctx: &mut Contexto) -> Result<Vec<(PathBuf, fs::Metadata)>, Cancelado> {
    if ctx.esta_fora(pasta) {
        ctx.pulos.atalhos += 1;
        return Ok(Vec::new());
    }
    let pasta = caminho_longo(pasta);
    let lista = match fs::read_dir(&pasta) {
        Ok(l) => l,
        Err(e) => {
            ctx.negado(&e);
            return Ok(Vec::new());
        }
    };
    let mut saida = Vec::new();
    for entrada in lista {
        ctx.conferir()?;
        let Ok(entrada) = entrada else { continue };
        let Ok(meta) = entrada.metadata() else {
            continue;
        };
        if eh_atalho(&meta) {
            ctx.pulos.atalhos += 1;
            continue;
        }
        saida.push((entrada.path(), meta));
    }
    saida.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(saida)
}

/// Nomes das subpastas e dos atalhos de `pasta`. `None` se a lista não sai por
/// inteiro (pasta recusada ou ilegível); pasta que não existe é lista vazia.
pub fn nomes_das_pastas(
    pasta: &Path,
    ctx: &mut Contexto,
) -> Result<Option<Vec<String>>, Cancelado> {
    if ctx.esta_fora(pasta) {
        ctx.pulos.atalhos += 1;
        return Ok(None);
    }
    let pasta = caminho_longo(pasta);
    match fs::symlink_metadata(&pasta) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Some(Vec::new())),
        Err(e) => {
            ctx.negado(&e);
            return Ok(None);
        }
    }
    let lista = match fs::read_dir(&pasta) {
        Ok(l) => l,
        Err(e) => {
            ctx.negado(&e);
            return Ok(None);
        }
    };
    let mut nomes = Vec::new();
    for entrada in lista {
        ctx.conferir()?;
        let Ok((entrada, meta)) = entrada.and_then(|e| e.metadata().map(|m| (e, m))) else {
            return Ok(None);
        };
        if meta.is_dir() || eh_atalho(&meta) {
            nomes.push(entrada.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(Some(nomes))
}

/// A pasta existe e dá para listá-la? (Usado para conferir `sem_permissao`.)
pub fn leitura_negada(pasta: &Path) -> bool {
    matches!(
        fs::read_dir(caminho_longo(pasta)),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied
    )
}
