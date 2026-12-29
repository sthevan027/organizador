//! A lista fixa de locais e como cada um vira um item da análise.
//!
//! Tudo aqui só lê. Nenhum local vem da tela: a tela só recebe códigos.

use super::raizes::Raizes;
use super::sistema::{Programa, Sistema};
use super::varredura::{
    caminho_longo, eh_antigo, filhos, leitura_negada, mais_velho_que, nomes_das_pastas,
    sem_prefixo, varrer, varrer_varios, Cancelado, Contexto, Medida, Varrido,
};
use crate::contrato::{
    AcaoItem, Bloqueio, CodigoBloqueio, CodigoItem, Destino, EstadoItem, Grupo, Item,
    MotivoListagem, SubItem,
};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DIA: Duration = Duration::from_secs(86_400);
const MIB: u64 = 1024 * 1024;
const MAX_SUB_ITENS: usize = 200;
/// Quantos níveis abaixo de uma pasta de projetos o motor procura.
const PROFUNDIDADE_PROJETOS: u32 = 6;

/// Pastas (dentro da pasta do usuário) onde o motor procura projetos.
const PASTAS_DE_PROJETOS: [&str; 8] = [
    "Documents",
    "Desktop",
    "source",
    "repos",
    "dev",
    "projects",
    "code",
    "Projetos",
];

/// O que `verificar_item` precisa para conferir o bloqueio de novo.
#[derive(Debug, Clone, Default)]
pub struct Verif {
    /// Programa (ex.: `chrome.exe`) que, aberto, bloqueia o item.
    pub navegador: Option<&'static str>,
    /// Locais que precisam continuar legíveis.
    pub leitura: Vec<PathBuf>,
    /// Pastas de "restos de programas" listadas, para conferir de novo se algum
    /// programa passou a usá-las.
    pub restos: Vec<RestoVerif>,
    /// O que a limpeza pode apagar, por código de unidade (item ou sub-item).
    /// Nunca sai do motor: a tela só conhece códigos.
    pub alvos: Vec<Alvo>,
}

/// Que tipo de coisa um alvo é; define as regras da limpeza.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoAlvo {
    /// Locais fixos (temporários, caches): apaga o conteúdo, definitivo.
    Locais,
    /// A Lixeira do disco: esvazia.
    Lixeira,
    Download,
    Resto,
    Compilacao,
    NodeModules,
}

/// Uma unidade que a limpeza sabe apagar: o item inteiro (item sem
/// sub-itens) ou um sub-item.
#[derive(Debug, Clone)]
pub struct Alvo {
    pub codigo: String,
    pub tipo: TipoAlvo,
    pub caminhos: Vec<PathBuf>,
    /// Pasta do projeto (só para compilação e `node_modules`).
    pub projeto: Option<PathBuf>,
    /// Só para restos de programas: nome da pasta sem pontuação.
    pub norma: String,
    /// Só entram arquivos mais velhos que isto.
    pub idade: Option<Duration>,
    /// O que a análise mediu.
    pub bytes: u64,
    pub arquivos: u64,
}

/// Uma pasta de resto de programa listada na análise.
#[derive(Debug, Clone)]
pub struct RestoVerif {
    /// Código do sub-item.
    pub codigo: String,
    pub pasta: PathBuf,
    /// Nome da pasta sem pontuação, em minúsculas.
    pub norma: String,
}

pub type Tarefa = fn(&mut Corpo) -> Result<(), Cancelado>;

/// Cada passo da análise: código mostrado no progresso e a função.
pub const TAREFAS: [(&str, Tarefa); 18] = [
    ("temporarios_usuario", temporarios_usuario),
    ("relatorios_erro", relatorios_erro),
    ("cache_chrome", cache_chrome),
    ("cache_edge", cache_edge),
    ("cache_firefox", cache_firefox),
    ("cache_npm", cache_npm),
    ("cache_yarn", cache_yarn),
    ("cache_pip", cache_pip),
    ("cache_nuget", cache_nuget),
    ("cache_cargo", cache_cargo),
    ("pastas_compilacao", projetos),
    ("lixeira", lixeira),
    ("downloads_antigos", downloads_antigos),
    ("hibernacao", hibernacao),
    ("restos_programas", restos_programas),
    ("temporarios_windows", temporarios_windows),
    ("componentes_windows", componentes_windows),
    ("programas_grandes", programas_e_pastas_grandes),
];

pub struct Corpo<'a, 'b> {
    pub raizes: &'a Raizes,
    pub sistema: &'a dyn Sistema,
    pub ctx: Contexto<'b>,
    pub itens: Vec<Item>,
    pub verifs: HashMap<String, Verif>,
    pub bytes: u64,
    /// `Some(None)` = já perguntou e não deu para listar.
    processos: Option<Option<Vec<String>>>,
    caminhos: Option<Option<Vec<PathBuf>>>,
    programas: Option<(Vec<Programa>, bool)>,
}

impl<'a, 'b> Corpo<'a, 'b> {
    pub fn novo(raizes: &'a Raizes, sistema: &'a dyn Sistema, ctx: Contexto<'b>) -> Self {
        Self {
            raizes,
            sistema,
            ctx,
            itens: Vec::new(),
            verifs: HashMap::new(),
            bytes: 0,
            processos: None,
            caminhos: None,
            programas: None,
        }
    }

    /// `None` quando não deu para listar os processos.
    fn processo_aberto(&mut self, exe: &str) -> Option<bool> {
        let sistema = self.sistema;
        self.processos
            .get_or_insert_with(|| sistema.processos())
            .as_ref()
            .map(|l| l.iter().any(|p| p == exe))
    }

    /// Nomes e caminhos dos programas abertos; `None` se um dos dois falhou.
    fn programas_abertos(&mut self) -> Option<ProgramasAbertos> {
        let sistema = self.sistema;
        let nomes = self
            .processos
            .get_or_insert_with(|| sistema.processos())
            .clone()?;
        let caminhos = self
            .caminhos
            .get_or_insert_with(|| sistema.caminhos_de_processos())
            .clone()?;
        Some(ProgramasAbertos::novo(nomes, &caminhos))
    }

    /// Programas instalados segundo o Windows, e se a lista está completa.
    fn programas(&mut self) -> (Vec<Programa>, bool) {
        let sistema = self.sistema;
        self.programas
            .get_or_insert_with(|| sistema.programas())
            .clone()
    }

    fn agora(&self) -> SystemTime {
        self.ctx.agora
    }

    fn guardar(&mut self, item: Item, verif: Verif) {
        self.bytes = self.bytes.saturating_add(item.tamanho_bytes);
        self.verifs.insert(item.codigo.0.clone(), verif);
        self.itens.push(item);
    }
}

// ---------------------------------------------------------------------------
// Montagem de itens
// ---------------------------------------------------------------------------

struct Def {
    codigo: String,
    nome: String,
    explicacao: &'static str,
    motivo: Option<MotivoListagem>,
    grupo: Grupo,
    destino: Option<Destino>,
}

impl Def {
    fn nova(
        codigo: &str,
        nome: &str,
        explicacao: &'static str,
        motivo: Option<MotivoListagem>,
        grupo: Grupo,
        destino: Option<Destino>,
    ) -> Self {
        Self {
            codigo: codigo.to_string(),
            nome: nome.to_string(),
            explicacao,
            motivo,
            grupo,
            destino,
        }
    }
}

fn data(st: SystemTime) -> DateTime<Utc> {
    DateTime::<Utc>::from(st)
}

fn bloqueio(codigo: CodigoBloqueio) -> Option<Bloqueio> {
    Some(Bloqueio { codigo })
}

/// Deixa `estado` e `vem_marcado` coerentes com `bloqueio` e `precisa_admin`.
pub fn recalcular(item: &mut Item) {
    item.estado = if item.bloqueio.is_some() {
        EstadoItem::Bloqueado
    } else if item.precisa_admin {
        EstadoItem::PrecisaAdmin
    } else {
        EstadoItem::Disponivel
    };
    item.vem_marcado = item.grupo == Grupo::Seguro
        && item.bloqueio.is_none()
        && item.sub_itens.is_empty()
        && !item.precisa_admin;
}

fn montar(
    def: &Def,
    m: Medida,
    bloq: Option<Bloqueio>,
    precisa_admin: bool,
    subs: Vec<SubItem>,
    ultimo: Option<SystemTime>,
) -> Item {
    let (bytes, arquivos, estimado) = if subs.is_empty() {
        (m.bytes, m.arquivos, m.estimado)
    } else {
        (
            subs.iter().map(|s| s.tamanho_bytes).sum(),
            subs.iter().map(|s| s.quantidade_arquivos).sum(),
            subs.iter().any(|s| s.tamanho_estimado),
        )
    };
    let mut item = Item {
        codigo: CodigoItem(def.codigo.clone()),
        nome: def.nome.clone(),
        explicacao: def.explicacao.to_string(),
        motivo_listagem: def.motivo,
        grupo: def.grupo,
        estado: EstadoItem::Disponivel,
        destino: def.destino,
        tamanho_bytes: bytes,
        tamanho_estimado: estimado,
        quantidade_arquivos: arquivos,
        precisa_admin,
        vem_marcado: false,
        bloqueio: bloq,
        acao: None,
        ultimo_uso: ultimo.map(data),
        ultimo_uso_confiavel: false,
        sub_itens: subs,
    };
    recalcular(&mut item);
    item
}

struct Candidato {
    nome: String,
    caminho: PathBuf,
    medida: Medida,
    /// Pasta do projeto, quando o candidato é de um projeto.
    projeto: Option<PathBuf>,
}

/// Sub-itens dos maiores para os menores (empate: pelo caminho), com no
/// máximo [`MAX_SUB_ITENS`]. Os códigos são `<item>_01`, `<item>_02`...
fn sub_itens(item: &str, mut lista: Vec<Candidato>) -> (Vec<SubItem>, Vec<Candidato>) {
    lista.sort_by(|a, b| {
        b.medida
            .bytes
            .cmp(&a.medida.bytes)
            .then_with(|| a.caminho.cmp(&b.caminho))
    });
    lista.truncate(MAX_SUB_ITENS);
    let subs = lista
        .iter()
        .enumerate()
        .map(|(i, c)| SubItem {
            codigo: CodigoItem(format!("{item}_{:02}", i + 1)),
            nome: c.nome.clone(),
            caminho_exibicao: Some(sem_prefixo(&c.caminho).to_string_lossy().into_owned()),
            tamanho_bytes: c.medida.bytes,
            tamanho_estimado: c.medida.estimado,
            quantidade_arquivos: c.medida.arquivos,
            bloqueio: None,
        })
        .collect();
    (subs, lista)
}

/// Um alvo por sub-item, na mesma ordem dos candidatos.
fn alvos_de(
    item: &str,
    candidatos: &[Candidato],
    tipo: TipoAlvo,
    idade: Option<Duration>,
) -> Vec<Alvo> {
    candidatos
        .iter()
        .enumerate()
        .map(|(i, c)| Alvo {
            codigo: format!("{item}_{:02}", i + 1),
            tipo,
            caminhos: vec![c.caminho.clone()],
            projeto: c.projeto.clone(),
            norma: normalizar(&nome_de(&c.caminho)),
            idade,
            bytes: c.medida.bytes,
            arquivos: c.medida.arquivos,
        })
        .collect()
}

fn nome_de(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Um item que é a soma de um ou mais locais fixos.
fn simples(
    c: &mut Corpo,
    def: Def,
    locais: Vec<PathBuf>,
    idade: Option<Duration>,
    navegador: Option<&'static str>,
) -> Result<(), Cancelado> {
    let (m, sem_leitura) = match varrer_varios(&locais, idade, &mut c.ctx)? {
        Varrido::Inexistente | Varrido::Atalho => return Ok(()),
        Varrido::Negado => (Medida::default(), true),
        Varrido::Medido(m) => (m, false),
    };
    if !sem_leitura && m.bytes == 0 && m.arquivos == 0 {
        return Ok(());
    }
    let mut bloq = if sem_leitura {
        bloqueio(CodigoBloqueio::SemPermissao)
    } else {
        None
    };
    if let Some(exe) = navegador {
        // Não saber se o navegador está aberto vale como aberto.
        if c.processo_aberto(exe).unwrap_or(true) {
            bloq = bloqueio(CodigoBloqueio::NavegadorAberto);
        }
    }
    let item = montar(&def, m, bloq, false, Vec::new(), None);
    let alvos = vec![Alvo {
        codigo: def.codigo.clone(),
        tipo: TipoAlvo::Locais,
        caminhos: locais.clone(),
        projeto: None,
        norma: String::new(),
        idade,
        bytes: m.bytes,
        arquivos: m.arquivos,
    }];
    c.guardar(
        item,
        Verif {
            navegador,
            leitura: locais,
            alvos,
            ..Verif::default()
        },
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Seguro
// ---------------------------------------------------------------------------

fn temporarios_usuario(c: &mut Corpo) -> Result<(), Cancelado> {
    let def = Def::nova(
        "temporarios_usuario",
        "Arquivos temporários",
        "Sobras que os programas deixam enquanto trabalham. Só entram os com mais de 7 dias. Podem ser apagados sem perder nada seu.",
        Some(MotivoListagem::MaisDe7Dias),
        Grupo::Seguro,
        Some(Destino::Definitivo),
    );
    let local = vec![c.raizes.temp_usuario()];
    simples(c, def, local, Some(7 * DIA), None)
}

fn relatorios_erro(c: &mut Corpo) -> Result<(), Cancelado> {
    let def = Def::nova(
        "relatorios_erro",
        "Relatórios de erro",
        "Registros que o Windows guarda quando um programa trava. Só entram os com mais de 30 dias.",
        Some(MotivoListagem::MaisDe30Dias),
        Grupo::Seguro,
        Some(Destino::Definitivo),
    );
    let l = &c.raizes.local_appdata;
    let wer = l.join("Microsoft").join("Windows").join("WER");
    let locais = vec![
        l.join("CrashDumps"),
        wer.join("ReportArchive"),
        wer.join("ReportQueue"),
    ];
    simples(c, def, locais, Some(30 * DIA), None)
}

// ---------------------------------------------------------------------------
// Você decide: caches
// ---------------------------------------------------------------------------

const PASTAS_DE_CACHE_NAVEGADOR: [&str; 3] = ["Cache", "Code Cache", "GPUCache"];

fn caches_chromium(c: &mut Corpo, dados: PathBuf) -> Result<Vec<PathBuf>, Cancelado> {
    let mut locais = Vec::new();
    for (caminho, meta) in filhos(&dados, &mut c.ctx)? {
        let nome = nome_de(&caminho);
        if meta.is_dir() && (nome == "Default" || nome.starts_with("Profile ")) {
            for sub in PASTAS_DE_CACHE_NAVEGADOR {
                locais.push(caminho.join(sub));
            }
        }
    }
    Ok(locais)
}

const EXPLICA_CACHE_NAVEGADOR: &str = "Páginas e imagens guardadas para abrir mais rápido. O navegador refaz sozinho. Senhas, histórico e cookies não são tocados.";

fn cache_chrome(c: &mut Corpo) -> Result<(), Cancelado> {
    let dados = c
        .raizes
        .local_appdata
        .join("Google")
        .join("Chrome")
        .join("User Data");
    let locais = caches_chromium(c, dados)?;
    let def = Def::nova(
        "cache_chrome",
        "Cache do Chrome",
        EXPLICA_CACHE_NAVEGADOR,
        Some(MotivoListagem::CacheRefeitoSozinho),
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    simples(c, def, locais, None, Some("chrome.exe"))
}

fn cache_edge(c: &mut Corpo) -> Result<(), Cancelado> {
    let dados = c
        .raizes
        .local_appdata
        .join("Microsoft")
        .join("Edge")
        .join("User Data");
    let locais = caches_chromium(c, dados)?;
    let def = Def::nova(
        "cache_edge",
        "Cache do Edge",
        EXPLICA_CACHE_NAVEGADOR,
        Some(MotivoListagem::CacheRefeitoSozinho),
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    simples(c, def, locais, None, Some("msedge.exe"))
}

fn cache_firefox(c: &mut Corpo) -> Result<(), Cancelado> {
    let perfis = c
        .raizes
        .local_appdata
        .join("Mozilla")
        .join("Firefox")
        .join("Profiles");
    let mut locais = Vec::new();
    for (caminho, meta) in filhos(&perfis, &mut c.ctx)? {
        if meta.is_dir() {
            locais.push(caminho.join("cache2"));
        }
    }
    let def = Def::nova(
        "cache_firefox",
        "Cache do Firefox",
        EXPLICA_CACHE_NAVEGADOR,
        Some(MotivoListagem::CacheRefeitoSozinho),
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    simples(c, def, locais, None, Some("firefox.exe"))
}

fn cache_de_programacao(
    c: &mut Corpo,
    codigo: &str,
    nome: &str,
    local: PathBuf,
) -> Result<(), Cancelado> {
    let def = Def::nova(
        codigo,
        nome,
        "Pacotes baixados que o programa guarda. Se precisar de novo, ele baixa outra vez (com internet).",
        Some(MotivoListagem::CacheRefeitoSozinho),
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    simples(c, def, vec![local], None, None)
}

fn cache_npm(c: &mut Corpo) -> Result<(), Cancelado> {
    let l = c.raizes.local_appdata.join("npm-cache");
    cache_de_programacao(c, "cache_npm", "Cache do npm", l)
}

fn cache_yarn(c: &mut Corpo) -> Result<(), Cancelado> {
    let l = c.raizes.local_appdata.join("Yarn").join("Cache");
    cache_de_programacao(c, "cache_yarn", "Cache do Yarn", l)
}

fn cache_pip(c: &mut Corpo) -> Result<(), Cancelado> {
    let l = c.raizes.local_appdata.join("pip").join("Cache");
    cache_de_programacao(c, "cache_pip", "Cache do pip (Python)", l)
}

fn cache_nuget(c: &mut Corpo) -> Result<(), Cancelado> {
    let l = c.raizes.local_appdata.join("NuGet").join("v3-cache");
    cache_de_programacao(c, "cache_nuget", "Cache do NuGet (.NET)", l)
}

fn cache_cargo(c: &mut Corpo) -> Result<(), Cancelado> {
    let l = c
        .raizes
        .usuario
        .join(".cargo")
        .join("registry")
        .join("cache");
    cache_de_programacao(c, "cache_cargo", "Cache do Cargo (Rust)", l)
}

// ---------------------------------------------------------------------------
// Você decide: pastas de compilação e node_modules
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum TipoPasta {
    Compilacao,
    NodeModules,
}

struct Achado {
    pasta: PathBuf,
    projeto: PathBuf,
    tipo: TipoPasta,
}

pub(super) fn tem_arquivo_com_extensao(dir: &Path, extensoes: &[&str]) -> bool {
    let Ok(lista) = fs::read_dir(caminho_longo(dir)) else {
        return false;
    };
    lista.flatten().any(|e| {
        e.path()
            .extension()
            .map(|x| extensoes.iter().any(|y| x.eq_ignore_ascii_case(y)))
            .unwrap_or(false)
    })
}

pub(super) fn tem_arquivo(dir: &Path, nome: &str) -> bool {
    fs::symlink_metadata(caminho_longo(&dir.join(nome)))
        .map(|m| m.is_file())
        .unwrap_or(false)
}

/// Procura pastas de compilação e `node_modules` ao lado de um arquivo de
/// projeto. Não entra nelas e não segue atalhos.
fn procurar_projetos(
    dir: &Path,
    nivel: u32,
    c: &mut Corpo,
    achados: &mut Vec<Achado>,
) -> Result<(), Cancelado> {
    for (caminho, meta) in filhos(dir, &mut c.ctx)? {
        if !meta.is_dir() {
            continue;
        }
        let nome = nome_de(&caminho).to_lowercase();
        match nome.as_str() {
            ".git" => {}
            "target" => {
                if tem_arquivo(dir, "Cargo.toml") {
                    achados.push(Achado {
                        pasta: caminho,
                        projeto: dir.to_path_buf(),
                        tipo: TipoPasta::Compilacao,
                    });
                } else {
                    c.ctx.pulos.nao_eh_de_projeto += 1;
                }
            }
            "node_modules" => {
                if tem_arquivo(dir, "package.json") {
                    achados.push(Achado {
                        pasta: caminho,
                        projeto: dir.to_path_buf(),
                        tipo: TipoPasta::NodeModules,
                    });
                } else {
                    c.ctx.pulos.nao_eh_de_projeto += 1;
                }
            }
            "bin" | "obj" if tem_arquivo_com_extensao(dir, &["csproj", "fsproj", "vbproj"]) => {
                achados.push(Achado {
                    pasta: caminho,
                    projeto: dir.to_path_buf(),
                    tipo: TipoPasta::Compilacao,
                });
            }
            _ => {
                if nivel < PROFUNDIDADE_PROJETOS {
                    procurar_projetos(&caminho, nivel + 1, c, achados)?;
                }
            }
        }
    }
    Ok(())
}

/// Projeto sem nenhum arquivo mexido nos últimos 60 dias? Na dúvida, não.
pub(super) fn projeto_parado(
    dir: &Path,
    ctx: &mut Contexto,
    nivel: u32,
    visitados: &mut u32,
    mais_novo: &mut Option<SystemTime>,
) -> Result<bool, Cancelado> {
    let agora = ctx.agora;
    // Pasta que não dá para ler: não se sabe o que tem. Na dúvida, não.
    if fs::read_dir(caminho_longo(dir)).is_err() {
        return Ok(false);
    }
    for (caminho, meta) in filhos(dir, ctx)? {
        *visitados += 1;
        if *visitados > 20_000 {
            return Ok(false);
        }
        if meta.is_dir() {
            let nome = nome_de(&caminho).to_lowercase();
            if matches!(nome.as_str(), "node_modules" | ".git" | "target") {
                continue;
            }
            // Fundo demais para olhar: na dúvida, não está parado.
            if nivel >= 4 {
                return Ok(false);
            }
            if !projeto_parado(&caminho, ctx, nivel + 1, visitados, mais_novo)? {
                return Ok(false);
            }
        } else if !eh_antigo(&meta, agora, 60 * DIA) {
            return Ok(false);
        } else if let Ok(t) = meta.modified() {
            *mais_novo = (*mais_novo).max(Some(t));
        }
    }
    Ok(true)
}

fn projetos(c: &mut Corpo) -> Result<(), Cancelado> {
    let mut achados = Vec::new();
    for pasta in PASTAS_DE_PROJETOS {
        let base = c.raizes.usuario.join(pasta);
        if let Ok(m) = fs::symlink_metadata(caminho_longo(&base)) {
            if m.is_dir() && !super::varredura::eh_atalho(&m) {
                procurar_projetos(&base, 0, c, &mut achados)?;
            }
        }
    }
    let mut compilacao: Vec<Candidato> = Vec::new();
    let mut modulos: Vec<Candidato> = Vec::new();
    let mut ultimo_modulos: Option<SystemTime> = None;
    for a in achados {
        c.ctx.conferir_ja()?;
        let alvo = nome_de(&a.pasta);
        // Só entra se o Git do projeto ignora a pasta (regra 5 do plano).
        if !c.sistema.git_ignora(&a.projeto, &alvo) {
            c.ctx.pulos.nao_eh_de_projeto += 1;
            continue;
        }
        let mut parado_desde = None;
        if a.tipo == TipoPasta::NodeModules {
            let mut visitados = 0;
            if !projeto_parado(&a.projeto, &mut c.ctx, 0, &mut visitados, &mut parado_desde)? {
                c.ctx.pulos.recentes += 1;
                continue;
            }
        }
        let Varrido::Medido(m) = varrer(&a.pasta, None, &mut c.ctx)? else {
            continue;
        };
        // Com `.git` dentro, ou sem ler tudo, a pasta não entra na lista.
        if m.tem_git || m.estimado {
            c.ctx.pulos.nao_eh_de_projeto += 1;
            continue;
        }
        if m.bytes == 0 {
            continue;
        }
        let candidato = Candidato {
            nome: format!("{} ({})", alvo, nome_de(&a.projeto)),
            caminho: a.pasta,
            medida: m,
            projeto: Some(a.projeto),
        };
        match a.tipo {
            TipoPasta::Compilacao => compilacao.push(candidato),
            TipoPasta::NodeModules => {
                ultimo_modulos = ultimo_modulos.max(parado_desde);
                modulos.push(candidato);
            }
        }
    }
    if !compilacao.is_empty() {
        let def = Def::nova(
            "pastas_compilacao",
            "Pastas de compilação",
            "Resultado de compilar projetos seus (ex.: a pasta target do Rust). Só entram as que têm o arquivo do projeto ao lado e que o Git ignora. Refeitas na próxima compilação.",
            Some(MotivoListagem::PastaDeCompilacao),
            Grupo::VoceDecide,
            Some(Destino::Definitivo),
        );
        let (subs, cands) = sub_itens("pastas_compilacao", compilacao);
        let alvos = alvos_de("pastas_compilacao", &cands, TipoAlvo::Compilacao, None);
        let item = montar(&def, Medida::default(), None, false, subs, None);
        c.guardar(
            item,
            Verif {
                alvos,
                ..Verif::default()
            },
        );
    }
    if !modulos.is_empty() {
        let def = Def::nova(
            "node_modules_parados",
            "node_modules de projetos parados",
            "Bibliotecas baixadas de projetos que você não mexe há mais de 60 dias. O comando de instalar do projeto baixa tudo de novo.",
            Some(MotivoListagem::ProjetoParadoHa60Dias),
            Grupo::VoceDecide,
            Some(Destino::Definitivo),
        );
        let (subs, cands) = sub_itens("node_modules_parados", modulos);
        let alvos = alvos_de("node_modules_parados", &cands, TipoAlvo::NodeModules, None);
        let item = montar(&def, Medida::default(), None, false, subs, ultimo_modulos);
        c.guardar(
            item,
            Verif {
                alvos,
                ..Verif::default()
            },
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Você decide: Lixeira, downloads, hibernação, possíveis restos de programas
// ---------------------------------------------------------------------------

fn lixeira(c: &mut Corpo) -> Result<(), Cancelado> {
    let def = Def::nova(
        "lixeira",
        "Lixeira",
        "O que você já apagou e ainda está na Lixeira. Esvaziar libera o espaço e não tem volta.",
        None,
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    let local = vec![c.raizes.disco.join("$Recycle.Bin")];
    simples(c, def, local, None, None)?;
    if let Some(v) = c.verifs.get_mut("lixeira") {
        for a in &mut v.alvos {
            a.tipo = TipoAlvo::Lixeira;
        }
    }
    Ok(())
}

fn downloads_antigos(c: &mut Corpo) -> Result<(), Cancelado> {
    let pasta = c.raizes.usuario.join("Downloads");
    let agora = c.agora();
    let mut lista = Vec::new();
    let mut mais_novo: Option<SystemTime> = None;
    for (caminho, meta) in filhos(&pasta, &mut c.ctx)? {
        let (medida, antigo) = if meta.is_file() {
            let m = Medida {
                bytes: meta.len(),
                arquivos: 1,
                estimado: false,
                ultimo: meta.modified().ok(),
                tem_git: false,
            };
            (m, eh_antigo(&meta, agora, 90 * DIA))
        } else if meta.is_dir() {
            match varrer(&caminho, None, &mut c.ctx)? {
                // Parte ilegível: a data mais nova é desconhecida. Na dúvida, não.
                Varrido::Medido(m) if m.arquivos > 0 && !m.estimado => {
                    let antigo = m
                        .ultimo
                        .map(|u| mais_velho_que(u, agora, 90 * DIA))
                        .unwrap_or(false);
                    (m, antigo)
                }
                _ => continue,
            }
        } else {
            continue;
        };
        if antigo {
            mais_novo = mais_novo.max(medida.ultimo);
            lista.push(Candidato {
                nome: nome_de(&caminho),
                caminho,
                medida,
                projeto: None,
            });
        }
    }
    if lista.is_empty() {
        return Ok(());
    }
    let def = Def::nova(
        "downloads_antigos",
        "Downloads antigos",
        "Arquivos da pasta Downloads que ninguém mexe há mais de 90 dias. Você escolhe um a um; vão para a Lixeira.",
        Some(MotivoListagem::SemUsoHa90Dias),
        Grupo::VoceDecide,
        Some(Destino::Lixeira),
    );
    let (subs, cands) = sub_itens("downloads_antigos", lista);
    let alvos = alvos_de(
        "downloads_antigos",
        &cands,
        TipoAlvo::Download,
        Some(90 * DIA),
    );
    let item = montar(&def, Medida::default(), None, false, subs, mais_novo);
    c.guardar(
        item,
        Verif {
            alvos,
            ..Verif::default()
        },
    );
    Ok(())
}

fn hibernacao(c: &mut Corpo) -> Result<(), Cancelado> {
    c.ctx.conferir_ja()?;
    let arquivo = caminho_longo(&c.raizes.disco.join("hiberfil.sys"));
    let (bytes, estimado) = match fs::symlink_metadata(&arquivo) {
        Ok(m) if m.is_file() => (m.len(), false),
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => (0, true),
    };
    let def = Def::nova(
        "hibernacao",
        "Hibernação",
        "Arquivo que guarda o estado do computador ao hibernar. Desligar a hibernação libera o espaço, mas o computador deixa de hibernar e o início rápido some. Dá para ligar de novo.",
        None,
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    let m = Medida {
        bytes,
        arquivos: u64::from(!estimado),
        estimado,
        ultimo: None,
        tem_git: false,
    };
    // Mexer na hibernação pede administrador; a análise só mostra.
    let item = montar(&def, m, None, true, Vec::new(), None);
    c.guardar(item, Verif::default());
    Ok(())
}

fn normalizar(t: &str) -> String {
    t.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

const PASTAS_DO_SISTEMA: [&str; 12] = [
    "microsoft",
    "windows",
    "temp",
    "packages",
    "programs",
    "d3dscache",
    "connecteddevices",
    "virtualstore",
    "publishers",
    "comms",
    "low",
    "crashdumps",
];

/// Forma comparável de uma pasta: caminho real (sem `..`, sem nome curto 8.3,
/// com atalhos de pasta resolvidos), minúscula, só barra invertida, sem prefixo
/// de caminho longo e sem barra no fim. Pasta que não existe (mais) é
/// normalizada só pelo texto: resolve `.` e `..`.
pub fn chave_de_pasta(p: &Path) -> String {
    let real = real_ou_texto(p);
    let t = sem_prefixo(&real)
        .to_string_lossy()
        .replace('/', "\\")
        .to_lowercase();
    t.trim_end_matches('\\').to_string()
}

/// Caminho real da pasta. Se ela não existe (mais), resolve `.` e `..` pelo
/// texto e usa o caminho real da parte que existe (assim o nome curto 8.3 da
/// pasta do usuário também não engana).
fn real_ou_texto(p: &Path) -> PathBuf {
    // Sem o prefixo `\\?\`: o Windows resolve os `..` sozinho.
    if let Ok(r) = fs::canonicalize(p) {
        return r;
    }
    let limpo = sem_pontos(p);
    let mut cauda: Vec<std::ffi::OsString> = Vec::new();
    let mut atual = limpo.clone();
    loop {
        if let Ok(r) = fs::canonicalize(caminho_longo(&atual)) {
            let mut saida = r;
            for parte in cauda.iter().rev() {
                saida.push(parte);
            }
            return saida;
        }
        match (atual.file_name().map(ToOwned::to_owned), atual.parent()) {
            (Some(nome), Some(pai)) => {
                cauda.push(nome);
                atual = pai.to_path_buf();
            }
            _ => return limpo,
        }
    }
}

/// Resolve `.` e `..` só pelo texto (sem tocar no disco).
fn sem_pontos(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut saida = PathBuf::new();
    for parte in p.components() {
        match parte {
            Component::CurDir => {}
            Component::ParentDir => {
                if !saida.pop() {
                    saida.push("..");
                }
            }
            outra => saida.push(outra.as_os_str()),
        }
    }
    saida
}

/// A pasta está no PATH ou tem uma pasta do PATH dentro dela?
pub(super) fn envolve_o_path(pasta: &Path, path: &[String]) -> bool {
    let f = chave_de_pasta(pasta);
    let prefixo = format!("{f}\\");
    path.iter().any(|p| *p == f || p.starts_with(&prefixo))
}

/// O que está aberto agora: nomes (sem `.exe`) e pastas dos programas.
pub struct ProgramasAbertos {
    nomes: Vec<String>,
    /// Chaves de pasta ([`chave_de_pasta`] só do texto, sem tocar no disco).
    caminhos: Vec<String>,
}

impl ProgramasAbertos {
    pub fn novo(nomes: Vec<String>, caminhos: &[PathBuf]) -> Self {
        Self {
            nomes: nomes
                .iter()
                .map(|n| normalizar(n.trim_end_matches(".exe")))
                .filter(|n| !n.is_empty())
                .collect(),
            caminhos: caminhos
                .iter()
                .map(|c| {
                    sem_prefixo(&sem_pontos(c))
                        .to_string_lossy()
                        .replace('/', "\\")
                        .to_lowercase()
                })
                .collect(),
        }
    }

    /// Algum programa aberto roda de dentro da pasta, ou tem o nome dela?
    pub fn usa(&self, pasta: &Path, norma: &str) -> bool {
        let f = chave_de_pasta(pasta);
        let bruta = sem_prefixo(&sem_pontos(pasta))
            .to_string_lossy()
            .replace('/', "\\")
            .to_lowercase();
        let por_pasta = self.caminhos.iter().any(|c| {
            [&f, &bruta]
                .iter()
                .any(|p| !p.is_empty() && c.starts_with(&format!("{}\\", p.trim_end_matches('\\'))))
        });
        let por_nome = !norma.is_empty()
            && self.nomes.iter().any(|n| {
                // Igual, ou um começa pelo outro (ex.: `code` e `codeinsiders`).
                let (curto, longo) = if n.len() <= norma.len() {
                    (n.as_str(), norma)
                } else {
                    (norma, n.as_str())
                };
                curto == longo || (curto.len() >= 5 && longo.starts_with(curto))
            });
        por_pasta || por_nome
    }
}

/// Arquivo com uma destas extensões tira a pasta de "restos": pode ser um
/// programa, um script ou um componente em uso. A limpeza não confia só nesta
/// regra (confere processos e PATH de novo).
const EXTENSOES_EXECUTAVEIS: [&str; 13] = [
    "exe", "cmd", "bat", "ps1", "dll", "com", "jar", "vbs", "msi", "lnk", "sys", "node", "psm1",
];

/// Tem algum executável ou script dentro (em qualquer nível)? Na dúvida
/// (parte ilegível, limite de leitura), diz que sim.
pub(super) fn tem_executavel(pasta: &Path, ctx: &mut Contexto) -> Result<bool, Cancelado> {
    let mut pilha = vec![caminho_longo(pasta)];
    let mut lidos: u32 = 0;
    while let Some(dir) = pilha.pop() {
        ctx.conferir_ja()?;
        let Ok(lista) = fs::read_dir(&dir) else {
            return Ok(true);
        };
        for e in lista {
            ctx.conferir()?;
            lidos += 1;
            if lidos > 200_000 {
                return Ok(true);
            }
            let Ok(e) = e else { return Ok(true) };
            let Ok(meta) = e.metadata() else {
                return Ok(true);
            };
            if super::varredura::eh_atalho(&meta) {
                continue;
            }
            if meta.is_dir() {
                pilha.push(e.path());
            } else if e
                .path()
                .extension()
                .map(|x| {
                    EXTENSOES_EXECUTAVEIS
                        .iter()
                        .any(|y| x.eq_ignore_ascii_case(y))
                })
                .unwrap_or(false)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// No lugar dos restos: só conta para a pessoa por que não foram procurados.
fn aviso_sem_restos(c: &mut Corpo) {
    let def = Def::nova(
        "restos_programas",
        "Possíveis restos de programas",
        "Não deu para conferir todas as pastas de programas do Windows. Por segurança, não procuramos restos de programas desta vez.",
        None,
        Grupo::SoParaSaber,
        None,
    );
    let item = montar(&def, Medida::default(), None, false, Vec::new(), None);
    c.guardar(item, Verif::default());
}

/// Nomes (sem pontuação) dos programas instalados. `None` se a lista não pôde
/// ser montada por inteiro.
fn nomes_instalados(c: &mut Corpo) -> Result<Option<Vec<String>>, Cancelado> {
    let (programas, completa) = c.programas();
    if !completa || c.raizes.sem_program_files {
        return Ok(None);
    }
    let mut instalados: Vec<String> = programas.iter().map(|p| normalizar(&p.nome)).collect();
    let mut pastas_de_programas = c.raizes.program_files.clone();
    let fixa = c.raizes.local_appdata.join("Programs");
    let informada = c.raizes.programas_do_usuario.clone();
    pastas_de_programas.extend(informada.filter(|p| *p != fixa));
    pastas_de_programas.push(fixa);
    for base in &pastas_de_programas {
        let Some(nomes) = nomes_das_pastas(base, &mut c.ctx)? else {
            return Ok(None);
        };
        instalados.extend(nomes.iter().map(|n| normalizar(n)));
    }
    Ok(Some(instalados))
}

fn restos_programas(c: &mut Corpo) -> Result<(), Cancelado> {
    let agora = c.agora();
    // Sem o PATH não dá para saber o que está em uso, e sem a lista inteira de
    // instalados não dá para saber o que sobrou: não lista nenhum resto.
    let Some(pastas_path) = c.sistema.pastas_do_path() else {
        aviso_sem_restos(c);
        return Ok(());
    };
    let path: Vec<String> = pastas_path.iter().map(|p| chave_de_pasta(p)).collect();
    // Programas abertos agora (por nome e por pasta). Se não der para listar,
    // o item aparece bloqueado: sem saber o que está aberto, nada é limpo.
    let abertos = c.programas_abertos();
    let Some(instalados) = nomes_instalados(c)? else {
        aviso_sem_restos(c);
        return Ok(());
    };
    let combina = |pasta: &str| {
        instalados
            .iter()
            .any(|p| p.len() >= 4 && (p.contains(pasta) || pasta.contains(p.as_str())))
    };

    let mut lista = Vec::new();
    let mut normas: Vec<(PathBuf, String)> = Vec::new();
    let appdata = c.raizes.appdata.clone();
    for (caminho, meta) in filhos(&appdata, &mut c.ctx)? {
        if !meta.is_dir() {
            continue;
        }
        let nome = nome_de(&caminho);
        let norma = normalizar(&nome);
        if norma.len() < 3
            || PASTAS_DO_SISTEMA.contains(&nome.to_lowercase().as_str())
            || combina(&norma)
        {
            continue;
        }
        if envolve_o_path(&caminho, &path) {
            continue;
        }
        // Programa aberto com esse nome, ou rodando de dentro da pasta (inclusive
        // programa portátil): não é resto.
        if abertos.as_ref().is_some_and(|a| a.usa(&caminho, &norma)) {
            continue;
        }
        let Varrido::Medido(m) = varrer(&caminho, None, &mut c.ctx)? else {
            continue;
        };
        // Parte ilegível: não se sabe a data mais nova. Na dúvida, não.
        if m.estimado {
            continue;
        }
        // Mexida há pouco: provavelmente de um programa que ainda roda.
        let recente = m
            .ultimo
            .map(|u| !mais_velho_que(u, agora, 30 * DIA))
            .unwrap_or(true);
        if m.bytes < MIB || recente {
            continue;
        }
        // Pasta com programa ou script dentro pode estar em uso.
        if tem_executavel(&caminho, &mut c.ctx)? {
            continue;
        }
        normas.push((caminho.clone(), norma));
        lista.push(Candidato {
            nome,
            caminho,
            medida: m,
            projeto: None,
        });
    }
    if lista.is_empty() {
        return Ok(());
    }
    let def = Def::nova(
        "restos_programas",
        "Possíveis restos de programas",
        "Pastas de configuração sem nenhum programa instalado com esse nome. Podem ser sobra de um programa removido, ou de um que guarda dados em outro lugar. Pastas com programas ou scripts dentro, ou que o Windows usa para achar comandos, ficam de fora. Nunca vêm marcadas; vão para a Lixeira.",
        Some(MotivoListagem::ProgramaNaoEncontrado),
        Grupo::VoceDecide,
        Some(Destino::Lixeira),
    );
    let (subs, cands) = sub_itens("restos_programas", lista);
    let alvos = alvos_de("restos_programas", &cands, TipoAlvo::Resto, Some(30 * DIA));
    let restos: Vec<RestoVerif> = subs
        .iter()
        .filter_map(|sub| {
            let (pasta, norma) = normas.iter().find(|(p, _)| {
                Some(sem_prefixo(p).to_string_lossy().into_owned()) == sub.caminho_exibicao
            })?;
            Some(RestoVerif {
                codigo: sub.codigo.0.clone(),
                pasta: pasta.clone(),
                norma: norma.clone(),
            })
        })
        .collect();
    let bloq = if abertos.is_none() {
        bloqueio(CodigoBloqueio::ProgramaEmUso)
    } else {
        None
    };
    let item = montar(&def, Medida::default(), bloq, false, subs, None);
    c.guardar(
        item,
        Verif {
            restos,
            alvos,
            ..Verif::default()
        },
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// Só com administrador: aparecem como "precisa de admin", tamanho estimado
// ---------------------------------------------------------------------------

fn temporarios_windows(c: &mut Corpo) -> Result<(), Cancelado> {
    let pasta = c.raizes.windows.join("Temp");
    let m = match varrer(&pasta, Some(7 * DIA), &mut c.ctx)? {
        Varrido::Medido(m) => m,
        Varrido::Negado => Medida::default(),
        Varrido::Inexistente | Varrido::Atalho => return Ok(()),
    };
    let def = Def::nova(
        "temporarios_windows",
        "Temporários do Windows",
        "Sobras do próprio Windows. Limpar pede permissão de administrador. O tamanho é estimado: o app só conta o que consegue ler sem essa permissão.",
        Some(MotivoListagem::MaisDe7Dias),
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    let m = Medida {
        estimado: true,
        ..m
    };
    let item = montar(&def, m, None, true, Vec::new(), None);
    c.guardar(item, Verif::default());
    Ok(())
}

fn componentes_windows(c: &mut Corpo) -> Result<(), Cancelado> {
    c.ctx.conferir_ja()?;
    let pasta = caminho_longo(&c.raizes.windows.join("WinSxS"));
    if !fs::symlink_metadata(pasta)
        .map(|m| m.is_dir())
        .unwrap_or(false)
    {
        return Ok(());
    }
    let def = Def::nova(
        "componentes_windows",
        "Componentes antigos de atualização",
        "Versões antigas de partes do Windows que as atualizações deixam. Só a ferramenta oficial do Windows limpa isso, pede administrador, pode demorar e não tem desfazer. O tamanho só é conhecido na hora de limpar.",
        None,
        Grupo::VoceDecide,
        Some(Destino::Definitivo),
    );
    let m = Medida {
        estimado: true,
        ..Medida::default()
    };
    let item = montar(&def, m, None, true, Vec::new(), None);
    c.guardar(item, Verif::default());
    Ok(())
}

// ---------------------------------------------------------------------------
// Só para saber
// ---------------------------------------------------------------------------

const MAX_PROGRAMAS_GRANDES: usize = 5;
const MAX_PASTAS_GRANDES: usize = 3;
const MINIMO_PROGRAMA: u64 = 100 * MIB;
const MINIMO_PASTA_GRANDE: u64 = 500 * MIB;

const PASTAS_JA_COBERTAS: [&str; 18] = [
    "appdata",
    "downloads",
    "desktop",
    "documents",
    "pictures",
    "music",
    "videos",
    "onedrive",
    "temp",
    "packages",
    "microsoft",
    "programs",
    "google",
    "mozilla",
    "npm-cache",
    "yarn",
    "pip",
    "nuget",
];

fn programas_e_pastas_grandes(c: &mut Corpo) -> Result<(), Cancelado> {
    // Programas grandes, pelo tamanho que eles mesmos informam.
    let mut programas: Vec<Programa> = c
        .programas()
        .0
        .into_iter()
        .filter(|p| p.tamanho_bytes.unwrap_or(0) >= MINIMO_PROGRAMA)
        .collect();
    programas.sort_by(|a, b| {
        b.tamanho_bytes
            .cmp(&a.tamanho_bytes)
            .then_with(|| a.nome.cmp(&b.nome))
    });
    programas.truncate(MAX_PROGRAMAS_GRANDES);
    for (i, p) in programas.into_iter().enumerate() {
        let def = Def {
            codigo: format!("programa_grande_{:02}", i + 1),
            nome: p.nome,
            explicacao: "Um dos maiores programas instalados. Quer desinstalar? O botão abre a tela de desinstalar do Windows; o app não desinstala sozinho. O tamanho é o que o próprio programa informa.",
            motivo: Some(MotivoListagem::MaiorProgramaInstalado),
            grupo: Grupo::SoParaSaber,
            destino: None,
        };
        let m = Medida {
            bytes: p.tamanho_bytes.unwrap_or(0),
            arquivos: 0,
            estimado: true,
            ultimo: None,
            tem_git: false,
        };
        let mut item = montar(&def, m, None, false, Vec::new(), None);
        item.acao = Some(AcaoItem::AbrirDesinstalar);
        c.guardar(item, Verif::default());
    }

    // Pastas grandes que nenhum outro item cobre.
    let mut candidatos = Vec::new();
    let bases = [c.raizes.local_appdata.clone(), c.raizes.usuario.clone()];
    for base in bases {
        for (caminho, meta) in filhos(&base, &mut c.ctx)? {
            let nome = nome_de(&caminho);
            if !meta.is_dir() {
                continue;
            }
            let baixo = nome.to_lowercase();
            if PASTAS_JA_COBERTAS.contains(&baixo.as_str()) || baixo.starts_with('.') {
                continue;
            }
            if let Varrido::Medido(m) = varrer(&caminho, None, &mut c.ctx)? {
                if m.bytes >= MINIMO_PASTA_GRANDE {
                    candidatos.push(Candidato {
                        nome,
                        caminho,
                        medida: m,
                        projeto: None,
                    });
                }
            }
        }
    }
    candidatos.sort_by(|a, b| {
        b.medida
            .bytes
            .cmp(&a.medida.bytes)
            .then_with(|| a.caminho.cmp(&b.caminho))
    });
    candidatos.truncate(MAX_PASTAS_GRANDES);
    for (i, cand) in candidatos.into_iter().enumerate() {
        let def = Def {
            codigo: format!("pasta_grande_{:02}", i + 1),
            nome: cand.nome,
            explicacao: "Uma das pastas que mais ocupam espaço. O app só mostra: não dá para saber sozinho se ainda é usada.",
            motivo: Some(MotivoListagem::PastaGrande),
            grupo: Grupo::SoParaSaber,
            destino: None,
        };
        let item = montar(&def, cand.medida, None, false, Vec::new(), None);
        c.guardar(item, Verif::default());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Conferir o bloqueio de novo (verificar_item)
// ---------------------------------------------------------------------------

/// O local existe, não é atalho e dá para ler?
fn local_medivel(l: &Path) -> bool {
    match fs::symlink_metadata(caminho_longo(l)) {
        Ok(m) if super::varredura::eh_atalho(&m) => false,
        Ok(m) if m.is_dir() => !leitura_negada(l),
        _ => false,
    }
}

/// Bloqueio de agora para um item da análise. Só lê.
pub fn bloqueio_agora(verif: &Verif, sistema: &dyn Sistema) -> Option<Bloqueio> {
    if let Some(exe) = verif.navegador {
        // Não saber se o navegador está aberto vale como aberto.
        let aberto = sistema
            .processos()
            .is_none_or(|lista| lista.iter().any(|p| p == exe));
        if aberto {
            return bloqueio(CodigoBloqueio::NavegadorAberto);
        }
    }
    // Restos de programas: sem a lista de programas abertos, nada é limpo.
    if !verif.restos.is_empty() && abertos_agora(sistema).is_none() {
        return bloqueio(CodigoBloqueio::ProgramaEmUso);
    }
    // Mesma regra da análise (`varrer_varios`): bloqueia quando nenhum local
    // pôde ser medido e algum foi negado. Local que não existe não conta.
    let negado = verif.leitura.iter().any(|l| leitura_negada(l));
    if negado && !verif.leitura.iter().any(|l| local_medivel(l)) {
        return bloqueio(CodigoBloqueio::SemPermissao);
    }
    None
}

/// Programas abertos agora; `None` se não deu para listar.
pub fn abertos_agora(sistema: &dyn Sistema) -> Option<ProgramasAbertos> {
    let nomes = sistema.processos()?;
    let caminhos = sistema.caminhos_de_processos()?;
    Some(ProgramasAbertos::novo(nomes, &caminhos))
}

/// Sub-itens de restos de programas que algum programa aberto usa agora.
/// Devolve os códigos dos sub-itens em uso. `None` = não deu para listar.
pub fn restos_em_uso(verif: &Verif, sistema: &dyn Sistema) -> Option<Vec<String>> {
    if verif.restos.is_empty() {
        return Some(Vec::new());
    }
    let abertos = abertos_agora(sistema)?;
    Some(
        verif
            .restos
            .iter()
            .filter(|r| abertos.usa(&r.pasta, &r.norma))
            .map(|r| r.codigo.clone())
            .collect(),
    )
}

/// Nome fixo de um item da lista (o histórico guarda só códigos e, ao ler de
/// volta, mostra este nome). `None` para código que não é da lista.
pub fn nome_do_item(codigo: &str) -> Option<&'static str> {
    Some(match codigo {
        "temporarios_usuario" => "Arquivos temporários",
        "relatorios_erro" => "Relatórios de erro",
        "cache_chrome" => "Cache do Chrome",
        "cache_edge" => "Cache do Edge",
        "cache_firefox" => "Cache do Firefox",
        "cache_npm" => "Cache do npm",
        "cache_yarn" => "Cache do Yarn",
        "cache_pip" => "Cache do pip (Python)",
        "cache_nuget" => "Cache do NuGet (.NET)",
        "cache_cargo" => "Cache do Cargo (Rust)",
        "pastas_compilacao" => "Pastas de compilação",
        "node_modules_parados" => "node_modules de projetos parados",
        "lixeira" => "Lixeira",
        "downloads_antigos" => "Downloads antigos",
        "hibernacao" => "Hibernação",
        "restos_programas" => "Possíveis restos de programas",
        "temporarios_windows" => "Temporários do Windows",
        "componentes_windows" => "Componentes antigos de atualização",
        _ => return None,
    })
}
