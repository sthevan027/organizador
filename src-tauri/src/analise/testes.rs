//! Testes do motor de análise. Só nomes inventados; tudo dentro de pastas
//! temporárias criadas pelo próprio teste.

// Antes dos submódulos, que também usam.
macro_rules! precisa_de_git {
    () => {
        if !git_disponivel() {
            assert!(std::env::var_os("GITHUB_ACTIONS").is_none(), "CI sem git");
            eprintln!("git não encontrado; teste pulado");
            return;
        }
    };
}

use super::*;
use crate::contrato::{AcaoItem, CodigoBloqueio, Destino, EstadoItem, MotivoListagem, MotivoPulo};
use sistema::{git_ignora_real, Programa};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};
use varredura::{caminho_longo, eh_atalho, Contexto};

mod limpeza_testes;

const DIA: Duration = Duration::from_secs(86_400);
const MIB: u64 = 1024 * 1024;

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

enum Git {
    Nunca,
    Lista(Vec<String>),
    Real,
}

struct Falso {
    processos: Mutex<Vec<String>>,
    /// Pastas dos programas abertos (o que o Windows informa de cada um).
    caminhos: Mutex<Vec<PathBuf>>,
    /// Com `true`, listar processos falha (`None`).
    processos_falham: AtomicBool,
    programas: Vec<Programa>,
    /// Com `true`, a lista de instalados vem incompleta.
    programas_incompletos: AtomicBool,
    git: Git,
    /// PATH que o sistema de mentira informa; `None` = não deu para ler.
    path: Option<Vec<PathBuf>>,
    /// Com `true`, perguntar pelos processos dá pânico (teste de falha).
    panica: AtomicBool,
    /// Resposta de "o Git versiona algo aqui?": `None` = o Git falhou.
    versionados: Mutex<Option<bool>>,
    /// Chamado a cada pergunta de processos (deixa o teste agir no meio da limpeza).
    gancho: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Falso {
    fn novo() -> Arc<Self> {
        Arc::new(Self {
            processos: Mutex::new(Vec::new()),
            caminhos: Mutex::new(Vec::new()),
            processos_falham: AtomicBool::new(false),
            programas: Vec::new(),
            programas_incompletos: AtomicBool::new(false),
            git: Git::Nunca,
            path: Some(Vec::new()),
            panica: AtomicBool::new(false),
            versionados: Mutex::new(Some(false)),
            gancho: Mutex::new(None),
        })
    }

    fn com_programas(programas: Vec<Programa>) -> Arc<Self> {
        Arc::new(Self {
            processos: Mutex::new(Vec::new()),
            caminhos: Mutex::new(Vec::new()),
            processos_falham: AtomicBool::new(false),
            programas,
            programas_incompletos: AtomicBool::new(false),
            git: Git::Nunca,
            path: Some(Vec::new()),
            panica: AtomicBool::new(false),
            versionados: Mutex::new(Some(false)),
            gancho: Mutex::new(None),
        })
    }

    fn com_git(git: Git) -> Arc<Self> {
        Arc::new(Self {
            processos: Mutex::new(Vec::new()),
            caminhos: Mutex::new(Vec::new()),
            processos_falham: AtomicBool::new(false),
            programas: Vec::new(),
            programas_incompletos: AtomicBool::new(false),
            git,
            path: Some(Vec::new()),
            panica: AtomicBool::new(false),
            versionados: Mutex::new(Some(false)),
            gancho: Mutex::new(None),
        })
    }

    fn com_path(programas: Vec<Programa>, path: Option<Vec<PathBuf>>) -> Arc<Self> {
        Arc::new(Self {
            processos: Mutex::new(Vec::new()),
            caminhos: Mutex::new(Vec::new()),
            processos_falham: AtomicBool::new(false),
            programas,
            programas_incompletos: AtomicBool::new(false),
            git: Git::Nunca,
            path,
            panica: AtomicBool::new(false),
            versionados: Mutex::new(Some(false)),
            gancho: Mutex::new(None),
        })
    }

    fn abrir(&self, exe: &str) {
        self.processos.lock().unwrap().push(exe.to_string());
    }

    /// Programa aberto que roda de `caminho` (arquivo `.exe`).
    fn abrir_em(&self, exe: &str, caminho: &Path) {
        self.abrir(exe);
        self.caminhos.lock().unwrap().push(caminho.to_path_buf());
    }

    fn fechar_tudo(&self) {
        self.processos.lock().unwrap().clear();
        self.caminhos.lock().unwrap().clear();
    }

    fn falhar_processos(&self, falhar: bool) {
        self.processos_falham.store(falhar, Ordering::Relaxed);
    }
}

impl Sistema for Falso {
    fn processos(&self) -> Option<Vec<String>> {
        assert!(!self.panica.load(Ordering::Relaxed), "falha de teste");
        let gancho = self.gancho.lock().unwrap().clone();
        if let Some(g) = gancho {
            g();
        }
        if self.processos_falham.load(Ordering::Relaxed) {
            return None;
        }
        Some(self.processos.lock().unwrap().clone())
    }

    fn caminhos_de_processos(&self) -> Option<Vec<PathBuf>> {
        if self.processos_falham.load(Ordering::Relaxed) {
            return None;
        }
        Some(self.caminhos.lock().unwrap().clone())
    }

    fn programas(&self) -> (Vec<Programa>, bool) {
        let completa = !self.programas_incompletos.load(Ordering::Relaxed);
        (self.programas.clone(), completa)
    }

    fn git_ignora(&self, projeto: &Path, alvo: &str) -> bool {
        match &self.git {
            Git::Nunca => false,
            Git::Lista(l) => l.iter().any(|x| x == alvo),
            Git::Real => git_ignora_real(projeto, alvo),
        }
    }

    fn git_versionados(&self, projeto: &Path, alvo: &str) -> Option<bool> {
        match &self.git {
            Git::Real => sistema::git_versionados_real(projeto, alvo),
            _ => *self.versionados.lock().unwrap(),
        }
    }

    fn pastas_do_path(&self) -> Option<Vec<PathBuf>> {
        self.path.clone()
    }
}

struct Arvore {
    dir: tempfile::TempDir,
}

impl Arvore {
    fn nova() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn raiz(&self) -> &Path {
        self.dir.path()
    }

    fn raizes(&self) -> Raizes {
        Raizes::de_teste(self.raiz()).unwrap()
    }

    fn caminho(&self, rel: &str) -> PathBuf {
        rel.split('/')
            .fold(self.raiz().to_path_buf(), |p, parte| p.join(parte))
    }

    /// Cria um arquivo com `n` bytes (e as pastas que faltam).
    fn arquivo(&self, rel: &str, n: u64) -> PathBuf {
        let p = self.caminho(rel);
        escrever(&p, n);
        p
    }

    fn pasta(&self, rel: &str) -> PathBuf {
        let p = self.caminho(rel);
        fs::create_dir_all(caminho_longo(&p)).unwrap();
        p
    }
}

fn escrever(p: &Path, n: u64) {
    let p = caminho_longo(p);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(&p, vec![b'x'; usize::try_from(n).unwrap()]).unwrap();
}

/// "Agora" 100 dias à frente: todo arquivo criado pelo teste fica "velho".
fn futuro() -> SystemTime {
    SystemTime::now() + 100 * DIA
}

fn rodar(arv: &Arvore, sistema: &dyn Sistema, agora: SystemTime) -> Saida {
    let cancelar = AtomicBool::new(false);
    match analisar(&arv.raizes(), sistema, agora, &cancelar, |_| {}) {
        Ok(saida) => saida,
        Err(_) => panic!("a análise não devia ser cancelada"),
    }
}

fn achar<'a>(itens: &'a [Item], codigo: &str) -> Option<&'a Item> {
    itens.iter().find(|i| i.codigo.0 == codigo)
}

fn marcados(itens: &[Item]) -> Vec<&str> {
    itens
        .iter()
        .filter(|i| i.vem_marcado)
        .map(|i| i.codigo.0.as_str())
        .collect()
}

/// Impressão digital da árvore inteira: caminhos, tamanhos, datas e conteúdo.
/// Não entra em atalhos.
fn hash_arvore(raiz: &Path) -> u64 {
    let mut entradas: Vec<(PathBuf, fs::Metadata)> = Vec::new();
    let mut pilha = vec![raiz.to_path_buf()];
    while let Some(dir) = pilha.pop() {
        for e in fs::read_dir(caminho_longo(&dir)).unwrap() {
            let e = e.unwrap();
            let meta = fs::symlink_metadata(e.path()).unwrap();
            if meta.is_dir() && !eh_atalho(&meta) {
                pilha.push(e.path());
            }
            entradas.push((e.path(), meta));
        }
    }
    entradas.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = DefaultHasher::new();
    for (caminho, meta) in &entradas {
        caminho.strip_prefix(raiz).unwrap_or(caminho).hash(&mut h);
        meta.is_dir().hash(&mut h);
        meta.len().hash(&mut h);
        meta.modified().ok().hash(&mut h);
        if meta.is_file() {
            fs::read(caminho).unwrap().hash(&mut h);
        }
    }
    entradas.len().hash(&mut h);
    h.finish()
}

#[derive(Default)]
struct Coletor {
    eventos: Mutex<Vec<ProgressoAnalise>>,
}

impl Emissor for Coletor {
    fn emitir(&self, p: &ProgressoAnalise) {
        self.eventos.lock().unwrap().push(p.clone());
    }
}

impl Coletor {
    fn todos(&self) -> Vec<ProgressoAnalise> {
        self.eventos.lock().unwrap().clone()
    }

    fn esperar_final(&self) -> Vec<ProgressoAnalise> {
        let limite = Instant::now() + Duration::from_secs(60);
        loop {
            let v = self.todos();
            if v.last().is_some_and(|p| p.estado.eh_final()) {
                return v;
            }
            assert!(Instant::now() < limite, "o evento final não chegou");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn relogio_futuro() -> SystemTime {
    futuro()
}

fn motor(arv: &Arvore, sistema: Arc<Falso>) -> Motor {
    Motor::novo_com_relogio(arv.raizes(), sistema, relogio_futuro)
}

fn esperar(motor: &Motor, id: &IdOperacao) -> Result<Analise, ErroContrato> {
    let limite = Instant::now() + Duration::from_secs(60);
    loop {
        match motor.resultado_analise(id) {
            Err(e) if e.codigo == CodigoErro::AnaliseEmAndamento => {
                assert!(Instant::now() < limite, "a análise não terminou");
                std::thread::sleep(Duration::from_millis(5));
            }
            outro => return outro,
        }
    }
}

fn analisar_com_motor(arv: &Arvore, sistema: Arc<Falso>) -> (Motor, Analise) {
    let m = motor(arv, sistema);
    let coletor = Arc::new(Coletor::default());
    let id = m.iniciar_analise(coletor.clone()).unwrap().analise_id;
    let analise = esperar(&m, &id).unwrap();
    coletor.esperar_final();
    (m, analise)
}

/// Uma árvore com um pouco de cada coisa da lista do plano.
fn arvore_completa() -> Arvore {
    let a = Arvore::nova();
    a.arquivo("usuario/AppData/Local/Temp/a.tmp", 1_000);
    a.arquivo("usuario/AppData/Local/Temp/pasta/b.tmp", 2_000);
    a.arquivo("usuario/AppData/Local/CrashDumps/x.dmp", 500);
    a.arquivo(
        "usuario/AppData/Local/Google/Chrome/User Data/Default/Cache/f1",
        4_000,
    );
    a.arquivo(
        "usuario/AppData/Local/Google/Chrome/User Data/Profile 1/Code Cache/f2",
        100,
    );
    a.arquivo("usuario/AppData/Local/npm-cache/p/pacote.tgz", 3_000);
    a.arquivo("$Recycle.Bin/S-1-5-21/lixo.bin", 6_000);
    a.arquivo("usuario/Downloads/instalador_velho.exe", 7_000);
    a.arquivo("usuario/Downloads/pasta_velha/dado.bin", 800);
    a.arquivo("hiberfil.sys", 9_000);
    a.arquivo("usuario/AppData/Roaming/ProgramaSumido/dados.bin", 2 * MIB);
    a.arquivo("usuario/AppData/Roaming/InstaladoPro/dados.bin", 2 * MIB);
    a.arquivo("Windows/Temp/w.tmp", 300);
    a.pasta("Windows/WinSxS");
    a
}

fn programas_falsos() -> Vec<Programa> {
    vec![
        Programa {
            nome: "Instalado Pro".into(),
            tamanho_bytes: Some(10 * MIB),
        },
        Programa {
            nome: "Programa Gigante".into(),
            tamanho_bytes: Some(5 * 1024 * MIB),
        },
    ]
}

// ---------------------------------------------------------------------------
// Caso E4: só o "Seguro" vem marcado
// ---------------------------------------------------------------------------

#[test]
fn e4_so_o_seguro_vem_marcado() {
    let arv = arvore_completa();
    let (_, analise) = analisar_com_motor(&arv, Falso::com_programas(programas_falsos()));
    assert!(analise.invariantes_ok());

    let mut marcados_ = marcados(&analise.itens);
    marcados_.sort_unstable();
    assert_eq!(marcados_, vec!["relatorios_erro", "temporarios_usuario"]);

    // Todo o resto não vem marcado.
    for item in &analise.itens {
        if item.grupo != Grupo::Seguro {
            assert!(!item.vem_marcado, "{} veio marcado", item.codigo.0);
        }
    }
    // Restos de programas e Lixeira nunca vêm marcados, e o motivo aparece.
    let restos = achar(&analise.itens, "restos_programas").expect("restos listados");
    assert!(!restos.vem_marcado);
    assert_eq!(
        restos.motivo_listagem,
        Some(MotivoListagem::ProgramaNaoEncontrado)
    );
    assert_eq!(restos.sub_itens.len(), 1, "só a pasta sem programa");
    assert_eq!(restos.destino, Some(Destino::Lixeira));
    let lixeira = achar(&analise.itens, "lixeira").expect("lixeira listada");
    assert!(!lixeira.vem_marcado);
    assert_eq!(lixeira.tamanho_bytes, 6_000);

    // Seguro: só o que é seguro, com a soma certa.
    assert_eq!(
        achar(&analise.itens, "temporarios_usuario")
            .unwrap()
            .tamanho_bytes,
        3_000
    );
    assert_eq!(
        achar(&analise.itens, "relatorios_erro")
            .unwrap()
            .tamanho_bytes,
        500
    );

    // Só para saber: sem destino, com a ação de abrir o desinstalar.
    let grande = achar(&analise.itens, "programa_grande_01").expect("programa grande");
    assert_eq!(grande.grupo, Grupo::SoParaSaber);
    assert_eq!(grande.acao, Some(AcaoItem::AbrirDesinstalar));
    assert_eq!(grande.destino, None);
    assert!(grande.tamanho_estimado);

    // O que a tela recebe é JSON válido de volta.
    let json = serde_json::to_string(&analise).unwrap();
    let volta: Analise = serde_json::from_str(&json).unwrap();
    assert_eq!(volta, analise);
}

#[test]
fn itens_de_admin_aparecem_bloqueados_ou_estimados_sem_pedir_permissao() {
    let arv = arvore_completa();
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    for codigo in ["temporarios_windows", "componentes_windows", "hibernacao"] {
        let item = achar(&s.itens, codigo).unwrap_or_else(|| panic!("{codigo} faltou"));
        assert!(item.precisa_admin);
        assert_eq!(item.estado, EstadoItem::PrecisaAdmin);
        assert!(!item.vem_marcado);
        assert!(item.invariantes_ok());
    }
    let temp = achar(&s.itens, "temporarios_windows").unwrap();
    assert!(temp.tamanho_estimado);
    assert_eq!(temp.tamanho_bytes, 300);
    assert_eq!(achar(&s.itens, "hibernacao").unwrap().tamanho_bytes, 9_000);
}

#[test]
fn soma_confere_com_as_pastas_de_teste() {
    let arv = arvore_completa();
    let s = rodar(
        &arv,
        Falso::com_programas(programas_falsos()).as_ref(),
        futuro(),
    );
    // O total anunciado é a soma dos itens.
    assert_eq!(
        s.bytes,
        s.itens.iter().map(|i| i.tamanho_bytes).sum::<u64>()
    );
    // Cada item com sub-itens soma exatamente os seus sub-itens.
    for item in &s.itens {
        assert!(item.invariantes_ok(), "{}", item.codigo.0);
        if !item.sub_itens.is_empty() {
            assert_eq!(
                item.tamanho_bytes,
                item.sub_itens.iter().map(|x| x.tamanho_bytes).sum::<u64>()
            );
        }
    }
    // Chrome: 4_000 + 100 de dois perfis diferentes.
    assert_eq!(
        achar(&s.itens, "cache_chrome").unwrap().tamanho_bytes,
        4_100
    );
    assert_eq!(
        achar(&s.itens, "cache_chrome").unwrap().quantidade_arquivos,
        2
    );
    assert_eq!(achar(&s.itens, "cache_npm").unwrap().tamanho_bytes, 3_000);
    // Downloads: arquivo de 7_000 + pasta de 800.
    let dl = achar(&s.itens, "downloads_antigos").unwrap();
    assert_eq!(dl.tamanho_bytes, 7_800);
    assert_eq!(dl.sub_itens.len(), 2);
    assert_eq!(dl.destino, Some(Destino::Lixeira));
}

#[test]
fn locais_fora_da_lista_fixa_nao_entram() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Local/Temp/dentro.tmp", 100);
    arv.arquivo("usuario/AppData/Local/OutraPasta/Temp/fora.tmp", 4_000);
    arv.arquivo("usuario/Documents/Temp/fora2.tmp", 5_000);
    arv.arquivo("usuario/Documents/relatorio.docx", 6_000);
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(s.itens.len(), 1);
    assert_eq!(s.itens[0].codigo.0, "temporarios_usuario");
    assert_eq!(s.itens[0].tamanho_bytes, 100);
}

// ---------------------------------------------------------------------------
// Caso 2: arquivo recente não é listado
// ---------------------------------------------------------------------------

#[test]
fn arquivos_recentes_nao_sao_listados() {
    let arv = arvore_completa();
    // Agora de verdade: tudo que o teste acabou de criar é recente.
    let s = rodar(&arv, Falso::novo().as_ref(), SystemTime::now());
    assert!(achar(&s.itens, "temporarios_usuario").is_none());
    assert!(achar(&s.itens, "relatorios_erro").is_none());
    assert!(achar(&s.itens, "downloads_antigos").is_none());
    assert!(achar(&s.itens, "restos_programas").is_none());
    assert!(s.pulos.recentes > 0);
    assert!(s.itens.iter().all(|i| !i.vem_marcado));
}

#[test]
fn arquivo_mexido_ha_pouco_fica_de_fora_e_o_velho_entra() {
    let arv = Arvore::nova();
    let velho = arv.arquivo("usuario/AppData/Local/Temp/velho.tmp", 100);
    let novo = arv.arquivo("usuario/AppData/Local/Temp/novo.tmp", 900);
    let agora = futuro();
    // O "novo" foi mexido uma hora antes do "agora" da análise.
    let f = fs::OpenOptions::new().write(true).open(&novo).unwrap();
    f.set_modified(agora - Duration::from_secs(3_600)).unwrap();
    drop(f);
    let _ = velho;
    let s = rodar(&arv, Falso::novo().as_ref(), agora);
    let item = achar(&s.itens, "temporarios_usuario").unwrap();
    assert_eq!(item.tamanho_bytes, 100);
    assert_eq!(item.quantidade_arquivos, 1);
    assert!(s.pulos.recentes >= 1);
}

// ---------------------------------------------------------------------------
// Caso E6: nada muda no disco
// ---------------------------------------------------------------------------

#[test]
fn e6_a_arvore_inteira_fica_igual_depois_da_analise() {
    let arv = arvore_completa();
    arv.arquivo("usuario/Documents/proj/Cargo.toml", 50);
    arv.arquivo("usuario/Documents/proj/target/debug/app.exe", 5_000);
    arv.arquivo("usuario/Documents/proj/.gitignore", 10);
    let antes = hash_arvore(arv.raiz());

    let sistema = Falso::com_git(Git::Lista(vec!["target".into()]));
    let (m, analise) = analisar_com_motor(&arv, sistema.clone());
    assert!(!analise.itens.is_empty());
    // Conferir um item de novo também só lê.
    let _ = m.verificar_item(&analise.analise_id, &CodigoItem("cache_chrome".into()));
    let _ = m.verificar_item(
        &analise.analise_id,
        &CodigoItem("downloads_antigos_01".into()),
    );
    // E o caminho direto, sem o motor.
    let _ = rodar(&arv, sistema.as_ref(), futuro());

    assert_eq!(hash_arvore(arv.raiz()), antes, "a análise mexeu no disco");
}

// ---------------------------------------------------------------------------
// Caso 3: atalhos (junction / link simbólico) não são seguidos
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn criar_junction(link: &Path, alvo: &Path) -> bool {
    Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(alvo)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
#[test]
fn caso3_junction_para_fora_nao_e_seguida() {
    let arv = Arvore::nova();
    let sentinela = Arvore::nova();
    sentinela.arquivo("segredo/importante.bin", 12_345);
    sentinela.arquivo("topo.bin", 777);
    let antes_sentinela = hash_arvore(sentinela.raiz());

    arv.arquivo("usuario/AppData/Local/Temp/normal.tmp", 100);
    let link = arv.caminho("usuario/AppData/Local/Temp/atalho");
    if !criar_junction(&link, sentinela.raiz()) {
        eprintln!("sem como criar junction aqui; teste pulado");
        return;
    }
    let antes = hash_arvore(arv.raiz());

    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    let item = achar(&s.itens, "temporarios_usuario").unwrap();
    assert_eq!(item.tamanho_bytes, 100, "entrou no atalho");
    assert_eq!(item.quantidade_arquivos, 1);
    assert!(s.pulos.atalhos >= 1);
    assert!(s.pulos.motivos().contains(&MotivoPulo::AtalhoParaFora));

    assert_eq!(hash_arvore(sentinela.raiz()), antes_sentinela);
    assert_eq!(hash_arvore(arv.raiz()), antes);
    // Tira só o atalho; o conteúdo do alvo tem de continuar lá.
    fs::remove_dir(&link).unwrap();
    assert!(sentinela.caminho("segredo/importante.bin").exists());
}

#[cfg(windows)]
#[test]
fn caso3_atalho_na_propria_raiz_do_item_e_pulado() {
    let arv = Arvore::nova();
    let sentinela = Arvore::nova();
    sentinela.arquivo("dado.bin", 4_321);
    arv.pasta("usuario/AppData/Local");
    let link = arv.caminho("usuario/AppData/Local/npm-cache");
    if !criar_junction(&link, sentinela.raiz()) {
        eprintln!("sem como criar junction aqui; teste pulado");
        return;
    }
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert!(achar(&s.itens, "cache_npm").is_none());
    assert!(s.pulos.atalhos >= 1);
    assert!(sentinela.caminho("dado.bin").exists());
    fs::remove_dir(&link).unwrap();
}

#[cfg(windows)]
#[test]
fn caso3_link_simbolico_nao_e_seguido() {
    let arv = Arvore::nova();
    let sentinela = Arvore::nova();
    sentinela.arquivo("dado.bin", 999);
    arv.arquivo("usuario/AppData/Local/Temp/normal.tmp", 10);
    let link = arv.caminho("usuario/AppData/Local/Temp/simbolico");
    if std::os::windows::fs::symlink_dir(sentinela.raiz(), &link).is_err() {
        eprintln!("sem privilégio para link simbólico; teste pulado");
        return;
    }
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(
        achar(&s.itens, "temporarios_usuario")
            .unwrap()
            .tamanho_bytes,
        10
    );
    assert!(s.pulos.atalhos >= 1);
    assert!(sentinela.caminho("dado.bin").exists());
    fs::remove_dir(&link).unwrap();
}

// ---------------------------------------------------------------------------
// Caso 5: acentos e caminho com mais de 260 caracteres
// ---------------------------------------------------------------------------

#[test]
fn caso5_acentos_e_caminho_longo_somam_certo_e_o_log_nao_vaza() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Local/Temp/relatório ção ü.tmp", 777);
    arv.arquivo("usuario/AppData/Local/Temp/pasta ñandú/ação final.log", 111);
    let mut fundo = arv.caminho("usuario/AppData/Local/Temp");
    for i in 0..6 {
        fundo = fundo.join(format!("{i}{}", "d".repeat(49)));
    }
    let longo = fundo.join("arquivo_com_nome_comprido.tmp");
    escrever(&longo, 1_234);
    assert!(
        sem_prefixo_len(&longo) > 260,
        "o caminho de teste precisa passar de 260"
    );

    let (_, analise) = analisar_com_motor(&arv, Falso::novo());
    let item = achar(&analise.itens, "temporarios_usuario").unwrap();
    assert_eq!(item.tamanho_bytes, 777 + 111 + 1_234);
    assert_eq!(item.quantidade_arquivos, 3);
    assert!(!item.tamanho_estimado, "houve erro de leitura");
    assert!(analise.invariantes_ok());

    // O log tem só códigos e números: nada de nome, caminho ou raiz.
    let log = registro::capturado().join("\n");
    assert!(!log.is_empty());
    let raiz = arv.raiz().to_string_lossy().into_owned();
    for proibido in [
        "relatório",
        "ção",
        "ñandú",
        "arquivo_com_nome",
        "Temp",
        "usuario",
        raiz.as_str(),
    ] {
        assert!(!log.contains(proibido), "o log vazou {proibido:?}");
    }
}

fn sem_prefixo_len(p: &Path) -> usize {
    p.to_string_lossy().chars().count()
}

// ---------------------------------------------------------------------------
// Caso 12: pastas de compilação só com o arquivo do projeto e ignoradas pelo Git
// ---------------------------------------------------------------------------

fn git_disponivel() -> bool {
    Command::new("git")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Repositório novo, já com índice (vazio), como qualquer projeto em uso.
fn git_init(pasta: &Path) {
    for args in [&["init", "-q"][..], &["read-tree", "--empty"][..]] {
        let st = Command::new("git")
            .arg("-C")
            .arg(pasta)
            .args(args)
            .status()
            .unwrap();
        assert!(st.success());
    }
}

#[test]
fn caso12_pasta_de_compilacao_so_com_projeto_e_git_ignorando() {
    precisa_de_git!();
    let arv = Arvore::nova();
    // Entra: Cargo.toml ao lado e o Git ignora.
    arv.arquivo("usuario/Documents/proj_ok/Cargo.toml", 20);
    arv.arquivo("usuario/Documents/proj_ok/.gitignore", 8);
    fs::write(
        arv.caminho("usuario/Documents/proj_ok/.gitignore"),
        "target/\n",
    )
    .unwrap();
    arv.arquivo("usuario/Documents/proj_ok/target/debug/app.bin", 5_000);
    git_init(&arv.caminho("usuario/Documents/proj_ok"));
    // Fora: tem Cargo.toml mas o Git não ignora a pasta.
    arv.arquivo("usuario/Documents/proj_sem_ignore/Cargo.toml", 20);
    arv.arquivo("usuario/Documents/proj_sem_ignore/target/x.bin", 700);
    git_init(&arv.caminho("usuario/Documents/proj_sem_ignore"));
    // Fora: pasta "target" sem arquivo de projeto ao lado.
    arv.arquivo("usuario/Documents/solta/.gitignore", 8);
    fs::write(
        arv.caminho("usuario/Documents/solta/.gitignore"),
        "target/\n",
    )
    .unwrap();
    arv.arquivo("usuario/Documents/solta/target/y.bin", 600);
    git_init(&arv.caminho("usuario/Documents/solta"));
    // Entra no .NET: obj com .csproj ao lado e ignorada.
    arv.arquivo("usuario/Documents/app_net/App.csproj", 20);
    fs::write(
        arv.caminho("usuario/Documents/app_net/.gitignore"),
        "obj/\nbin/\n",
    )
    .unwrap();
    arv.arquivo("usuario/Documents/app_net/obj/z.bin", 300);
    git_init(&arv.caminho("usuario/Documents/app_net"));
    // Fora: node_modules de projeto parado, mas sem .gitignore.
    arv.arquivo("usuario/Documents/js_sem/package.json", 20);
    arv.arquivo("usuario/Documents/js_sem/node_modules/m/i.js", 400);
    git_init(&arv.caminho("usuario/Documents/js_sem"));
    // Entra: node_modules ignorado de projeto parado.
    arv.arquivo("usuario/Documents/js_ok/package.json", 20);
    fs::write(
        arv.caminho("usuario/Documents/js_ok/.gitignore"),
        "node_modules/\n",
    )
    .unwrap();
    arv.arquivo("usuario/Documents/js_ok/node_modules/m/i.js", 2_000);
    git_init(&arv.caminho("usuario/Documents/js_ok"));

    let antes = hash_arvore(arv.raiz());
    let sistema = Falso::com_git(Git::Real);
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(
        hash_arvore(arv.raiz()),
        antes,
        "o Git ou a análise mexeram no disco"
    );

    let comp = achar(&s.itens, "pastas_compilacao").expect("compilação listada");
    assert_eq!(comp.sub_itens.len(), 2, "proj_ok e app_net");
    assert_eq!(comp.tamanho_bytes, 5_300);
    assert!(!comp.vem_marcado);
    assert_eq!(comp.grupo, Grupo::VoceDecide);
    let nomes: Vec<&str> = comp.sub_itens.iter().map(|x| x.nome.as_str()).collect();
    assert!(nomes.iter().any(|n| n.contains("proj_ok")));
    assert!(nomes.iter().any(|n| n.contains("app_net")));
    assert!(!nomes.iter().any(|n| n.contains("proj_sem_ignore")));
    assert!(!nomes.iter().any(|n| n.contains("solta")));

    let modulos = achar(&s.itens, "node_modules_parados").expect("node_modules listado");
    assert_eq!(modulos.tamanho_bytes, 2_000);
    assert_eq!(modulos.sub_itens.len(), 1);
    assert_eq!(
        modulos.motivo_listagem,
        Some(MotivoListagem::ProjetoParadoHa60Dias)
    );
    assert!(s.pulos.nao_eh_de_projeto >= 3);
    assert!(s.pulos.motivos().contains(&MotivoPulo::NaoEhDeProjeto));
}

#[test]
fn caso12_node_modules_de_projeto_mexido_ha_pouco_nao_entra() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/Documents/js/package.json", 20);
    let codigo = arv.arquivo("usuario/Documents/js/index.js", 20);
    arv.arquivo("usuario/Documents/js/node_modules/m/i.js", 5_000);
    let agora = futuro();
    let f = fs::OpenOptions::new().write(true).open(&codigo).unwrap();
    f.set_modified(agora - Duration::from_secs(3_600)).unwrap();
    drop(f);
    let s = rodar(
        &arv,
        Falso::com_git(Git::Lista(vec!["node_modules".into()])).as_ref(),
        agora,
    );
    assert!(achar(&s.itens, "node_modules_parados").is_none());
}

#[test]
fn caso12_compilacao_nao_entra_se_nao_houver_projeto_ao_lado() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/Documents/qualquer/target/a.bin", 1_000);
    let sistema = Falso::com_git(Git::Lista(vec!["target".into()]));
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert!(achar(&s.itens, "pastas_compilacao").is_none());
    assert!(s.pulos.nao_eh_de_projeto >= 1);
}

// ---------------------------------------------------------------------------
// Falta de permissão não quebra a análise
// ---------------------------------------------------------------------------

#[cfg(windows)]
struct Negar(PathBuf);

#[cfg(windows)]
impl Negar {
    fn novo(p: &Path) -> Option<Self> {
        let ok = Command::new("icacls")
            .arg(p)
            .args(["/deny", "*S-1-1-0:(RD)"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if ok && fs::read_dir(p).is_err() {
            Some(Self(p.to_path_buf()))
        } else {
            if ok {
                let _ = Command::new("icacls")
                    .arg(p)
                    .args(["/remove:d", "*S-1-1-0"])
                    .output();
            }
            None
        }
    }
}

#[cfg(windows)]
impl Drop for Negar {
    fn drop(&mut self) {
        let _ = Command::new("icacls")
            .arg(&self.0)
            .args(["/remove:d", "*S-1-1-0"])
            .output();
    }
}

#[cfg(windows)]
#[test]
fn pasta_sem_permissao_nao_quebra_e_o_total_vira_estimado() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Local/Temp/livre/a.tmp", 100);
    let negada = arv.pasta("usuario/AppData/Local/Temp/negada");
    arv.arquivo("usuario/AppData/Local/Temp/negada/b.tmp", 200);
    let Some(_guarda) = Negar::novo(&negada) else {
        eprintln!("sem como negar leitura aqui; teste pulado");
        return;
    };
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    let item = achar(&s.itens, "temporarios_usuario").unwrap();
    assert_eq!(item.tamanho_bytes, 100);
    assert!(item.tamanho_estimado);
    assert!(s.pulos.sem_permissao >= 1);
    assert!(s.pulos.motivos().contains(&MotivoPulo::SemPermissao));
    assert!(item.invariantes_ok());
}

#[cfg(windows)]
#[test]
fn item_inteiro_sem_permissao_fica_bloqueado_e_verificar_item_reconfere() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Local/Temp/a.tmp", 100);
    let raiz_npm = arv.pasta("usuario/AppData/Local/npm-cache");
    arv.arquivo("usuario/AppData/Local/npm-cache/p.tgz", 50);
    let Some(guarda) = Negar::novo(&raiz_npm) else {
        eprintln!("sem como negar leitura aqui; teste pulado");
        return;
    };
    let (m, analise) = analisar_com_motor(&arv, Falso::novo());
    let npm = achar(&analise.itens, "cache_npm").expect("item bloqueado aparece");
    assert_eq!(npm.estado, EstadoItem::Bloqueado);
    assert_eq!(
        npm.bloqueio.as_ref().unwrap().codigo,
        CodigoBloqueio::SemPermissao
    );
    assert!(!npm.vem_marcado);
    // Os outros itens seguem normais.
    assert!(
        achar(&analise.itens, "temporarios_usuario")
            .unwrap()
            .vem_marcado
    );

    let codigo = CodigoItem("cache_npm".into());
    let ainda = m.verificar_item(&analise.analise_id, &codigo).unwrap();
    assert_eq!(ainda.estado, EstadoItem::Bloqueado);
    drop(guarda);
    let livre = m.verificar_item(&analise.analise_id, &codigo).unwrap();
    assert_eq!(livre.bloqueio, None);
    assert_eq!(livre.estado, EstadoItem::Disponivel);
}

// ---------------------------------------------------------------------------
// verificar_item, resultado_analise, cancelar, operacao_atual
// ---------------------------------------------------------------------------

#[test]
fn verificar_item_ve_o_navegador_abrir_e_fechar() {
    let arv = arvore_completa();
    let sistema = Falso::novo();
    let (m, analise) = analisar_com_motor(&arv, sistema.clone());
    let id = analise.analise_id.clone();
    let chrome = CodigoItem("cache_chrome".into());
    assert_eq!(
        achar(&analise.itens, "cache_chrome").unwrap().bloqueio,
        None
    );

    sistema.abrir("chrome.exe");
    let item = m.verificar_item(&id, &chrome).unwrap();
    assert_eq!(item.estado, EstadoItem::Bloqueado);
    assert_eq!(
        item.bloqueio.unwrap().codigo,
        CodigoBloqueio::NavegadorAberto
    );
    assert!(!item.vem_marcado);
    // O resultado guardado também mudou.
    let guardada = m.resultado_analise(&id).unwrap();
    assert_eq!(
        achar(&guardada.itens, "cache_chrome").unwrap().estado,
        EstadoItem::Bloqueado
    );

    sistema.fechar_tudo();
    let item = m.verificar_item(&id, &chrome).unwrap();
    assert_eq!(item.estado, EstadoItem::Disponivel);
    assert_eq!(item.bloqueio, None);
    assert!(guardada.invariantes_ok());
}

#[test]
fn verificar_item_com_codigo_de_sub_item_devolve_o_item_pai() {
    let arv = arvore_completa();
    let (m, analise) = analisar_com_motor(&arv, Falso::novo());
    let sub = CodigoItem("downloads_antigos_01".into());
    let pai = m.verificar_item(&analise.analise_id, &sub).unwrap();
    assert_eq!(pai.codigo.0, "downloads_antigos");
}

#[test]
fn verificar_item_nao_mexe_em_item_seguro_sem_bloqueio() {
    let arv = arvore_completa();
    let (m, analise) = analisar_com_motor(&arv, Falso::novo());
    let item = m
        .verificar_item(
            &analise.analise_id,
            &CodigoItem("temporarios_usuario".into()),
        )
        .unwrap();
    assert!(item.vem_marcado);
    assert_eq!(item.estado, EstadoItem::Disponivel);
    // Item de admin continua pedindo admin.
    let h = m
        .verificar_item(&analise.analise_id, &CodigoItem("hibernacao".into()))
        .unwrap();
    assert_eq!(h.estado, EstadoItem::PrecisaAdmin);
    assert!(!h.vem_marcado);
}

#[test]
fn erros_de_estado_das_operacoes() {
    let arv = arvore_completa();
    let (m, analise) = analisar_com_motor(&arv, Falso::novo());
    let desconhecido = IdOperacao("nao-existe".into());
    let erro = |r: Result<Analise, ErroContrato>| r.unwrap_err().codigo;

    assert_eq!(
        erro(m.resultado_analise(&desconhecido)),
        CodigoErro::AnaliseNaoEncontrada
    );
    assert_eq!(
        m.verificar_item(&desconhecido, &CodigoItem("cache_npm".into()))
            .unwrap_err()
            .codigo,
        CodigoErro::AnaliseNaoEncontrada
    );
    let e = m
        .verificar_item(&analise.analise_id, &CodigoItem("nao_existe".into()))
        .unwrap_err();
    assert_eq!(e.codigo, CodigoErro::ItemDesconhecido);
    assert_eq!(e.item, Some(CodigoItem("nao_existe".into())));

    let mudo = Coletor::default();
    assert_eq!(
        m.cancelar(&desconhecido, &mudo).unwrap_err().codigo,
        CodigoErro::OperacaoNaoEncontrada
    );
    // Análise já terminada: `cancelar` devolve o estado final, sem erro.
    let r = m.cancelar(&analise.analise_id, &mudo).unwrap();
    assert_eq!(r.estado, EstadoOperacao::Concluida);
    assert!(m.operacao_atual().is_none());
    assert!(mudo.todos().is_empty(), "não há o que avisar");
}

#[test]
fn so_uma_operacao_por_vez() {
    let arv = arvore_completa();
    let m = motor(&arv, Falso::novo());

    // Emissor que trava no primeiro evento até o teste soltar.
    struct Trava {
        primeiro: AtomicBool,
        soltar: Mutex<mpsc::Receiver<()>>,
        eventos: Mutex<Vec<ProgressoAnalise>>,
    }
    impl Emissor for Trava {
        fn emitir(&self, p: &ProgressoAnalise) {
            self.eventos.lock().unwrap().push(p.clone());
            if !self.primeiro.swap(true, Ordering::SeqCst) {
                let _ = self.soltar.lock().unwrap().recv();
            }
        }
    }
    let (soltar, espera) = mpsc::channel();
    let trava = Arc::new(Trava {
        primeiro: AtomicBool::new(false),
        soltar: Mutex::new(espera),
        eventos: Mutex::new(Vec::new()),
    });
    let id = m.iniciar_analise(trava.clone()).unwrap().analise_id;

    // Segunda análise enquanto a primeira roda.
    let e = m.iniciar_analise(Arc::new(Coletor::default())).unwrap_err();
    assert_eq!(e.codigo, CodigoErro::JaExisteOperacaoEmAndamento);
    let atual = m.operacao_atual().expect("há operação em andamento");
    assert_eq!(atual.operacao_id, id);
    assert_eq!(atual.analise_id, id);
    assert_eq!(atual.tipo, TipoOperacao::Analise);
    assert_eq!(atual.estado, EstadoOperacao::EmAndamento);
    // Resultado ainda não existe.
    assert_eq!(
        m.resultado_analise(&id).unwrap_err().codigo,
        CodigoErro::AnaliseEmAndamento
    );
    assert_eq!(
        m.verificar_item(&id, &CodigoItem("cache_npm".into()))
            .unwrap_err()
            .codigo,
        CodigoErro::AnaliseEmAndamento
    );

    soltar.send(()).unwrap();
    assert!(esperar(&m, &id).is_ok());
    // Termina: dá para começar outra.
    let limite = Instant::now() + Duration::from_secs(10);
    while m.operacao_atual().is_some() {
        assert!(Instant::now() < limite);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(m.iniciar_analise(Arc::new(Coletor::default())).is_ok());
}

#[test]
fn cancelar_no_meio_da_analise() {
    let arv = arvore_completa();
    let m = motor(&arv, Falso::novo());

    // Cancela assim que chega o primeiro evento de progresso.
    struct Cancela {
        motor: Mutex<Option<Motor>>,
        eventos: Mutex<Vec<ProgressoAnalise>>,
        respostas: Mutex<Vec<EstadoOperacao>>,
    }
    impl Emissor for Cancela {
        fn emitir(&self, p: &ProgressoAnalise) {
            let primeiro = {
                let mut ev = self.eventos.lock().unwrap();
                ev.push(p.clone());
                ev.len() == 1
            };
            if primeiro {
                let motor = self.motor.lock().unwrap().clone().unwrap();
                let r = motor.cancelar(&p.operacao_id, self).unwrap();
                self.respostas.lock().unwrap().push(r.estado);
            }
        }
    }
    let c = Arc::new(Cancela {
        motor: Mutex::new(Some(m.clone())),
        eventos: Mutex::new(Vec::new()),
        respostas: Mutex::new(Vec::new()),
    });
    let id = m.iniciar_analise(c.clone()).unwrap().analise_id;

    let limite = Instant::now() + Duration::from_secs(60);
    let eventos = loop {
        let v = c.eventos.lock().unwrap().clone();
        if v.last().is_some_and(|p| p.estado.eh_final()) {
            break v;
        }
        assert!(Instant::now() < limite, "o evento final não chegou");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        c.respostas.lock().unwrap().as_slice(),
        &[EstadoOperacao::Cancelando]
    );
    let ultimo = eventos.last().unwrap();
    assert_eq!(ultimo.estado, EstadoOperacao::Cancelada);
    assert_eq!(ultimo.operacao_id, id);
    // Só o último evento é final, e `cancelando` apareceu antes dele.
    assert_eq!(eventos.iter().filter(|p| p.estado.eh_final()).count(), 1);
    assert!(eventos
        .iter()
        .any(|p| p.estado == EstadoOperacao::Cancelando));
    // Sem resultado de análise cancelada; nada em andamento.
    assert_eq!(
        m.resultado_analise(&id).unwrap_err().codigo,
        CodigoErro::OperacaoCancelada
    );
    assert!(m.operacao_atual().is_none());
    assert_eq!(
        m.cancelar(&id, c.as_ref()).unwrap().estado,
        EstadoOperacao::Cancelada
    );
}

#[test]
fn a_varredura_olha_o_cancelamento_a_cada_128_entradas() {
    let flag = AtomicBool::new(false);
    let mut ctx = Contexto::novo(&flag, SystemTime::now());
    for _ in 0..127 {
        assert!(ctx.conferir().is_ok());
    }
    flag.store(true, Ordering::Relaxed);
    assert!(ctx.conferir().is_err());
    assert!(ctx.conferir_ja().is_err());
}

#[test]
fn varredura_cancelada_no_meio_de_uma_pasta_grande() {
    let arv = Arvore::nova();
    for i in 0..400 {
        arv.arquivo(&format!("usuario/AppData/Local/Temp/f{i}.tmp"), 1);
    }
    let cancelar = AtomicBool::new(false);
    let mut passos = 0;
    let r = analisar(
        &arv.raizes(),
        Falso::novo().as_ref(),
        futuro(),
        &cancelar,
        |_| {
            passos += 1;
            if passos == 2 {
                cancelar.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(r.is_err());
}

#[test]
fn no_maximo_10_eventos_por_segundo() {
    let base = Instant::now();
    let mut l = Limitador::novo();
    assert!(l.pode(base));
    assert!(!l.pode(base + Duration::from_millis(50)));
    assert!(!l.pode(base + Duration::from_millis(99)));
    assert!(l.pode(base + Duration::from_millis(100)));
    // Um evento por milissegundo durante um segundo inteiro.
    let mut l = Limitador::novo();
    let passou = (0..1_000u64)
        .filter(|ms| l.pode(base + Duration::from_millis(*ms)))
        .count();
    assert!(passou <= 10, "passaram {passou}");
    assert!(passou >= 9);
}

#[test]
fn eventos_do_progresso_seguem_o_contrato() {
    let arv = arvore_completa();
    let m = motor(&arv, Falso::novo());
    let c = Arc::new(Coletor::default());
    let id = m.iniciar_analise(c.clone()).unwrap().analise_id;
    let eventos = c.esperar_final();
    assert!(eventos.iter().all(|p| p.operacao_id == id));
    let ultimo = eventos.last().unwrap();
    assert_eq!(ultimo.estado, EstadoOperacao::Concluida);
    assert_eq!(ultimo.item_atual, None);
    assert_eq!(ultimo.erro, None);
    assert_eq!(
        ultimo.itens_total,
        Some(u32::try_from(TAREFAS.len()).unwrap())
    );
    assert_eq!(ultimo.itens_concluidos, ultimo.itens_total.unwrap());
    // Só o último é final.
    assert_eq!(eventos.iter().filter(|p| p.estado.eh_final()).count(), 1);
    // O progresso nunca anda para trás.
    let mut anterior = 0;
    for p in &eventos {
        assert!(p.itens_concluidos >= anterior);
        anterior = p.itens_concluidos;
        if let Some(c) = &p.item_atual {
            assert!(c.eh_valido());
        }
    }
    // O resultado já está pronto quando o evento final chega.
    assert!(m.resultado_analise(&id).is_ok());
    assert_eq!(ultimo.bytes_encontrados, {
        let a = m.resultado_analise(&id).unwrap();
        a.itens.iter().map(|i| i.tamanho_bytes).sum::<u64>()
    });
}

#[test]
fn a_analise_serve_pasta_inexistente_e_pasta_vazia_sem_item() {
    let arv = Arvore::nova();
    arv.pasta("usuario/AppData/Local/Temp");
    arv.pasta("usuario/Downloads");
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert!(s.itens.is_empty());
    assert_eq!(s.bytes, 0);
}

// ---------------------------------------------------------------------------
// Raiz de teste (E24): só no build de teste
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Revisão da Tarefa 3: possíveis restos de programas, ilegíveis, Lixeira, pânico
// ---------------------------------------------------------------------------

const AVISO_DE_RESTOS: &str = "Não deu para conferir todas as pastas de programas do Windows. Por segurança, não procuramos restos de programas desta vez.";

fn nomes_dos_restos(s: &Saida) -> Vec<String> {
    achar(&s.itens, "restos_programas")
        .map(|i| i.sub_itens.iter().map(|x| x.nome.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn resto_de_programa_no_path_ou_com_pasta_do_path_dentro_nao_e_listado() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/FerramentaNpm/dados.bin", 2 * MIB);
    arv.arquivo("usuario/AppData/Roaming/Suite/dados.bin", 2 * MIB);
    arv.pasta("usuario/AppData/Roaming/Suite/ferramentas");
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    let path = vec![
        arv.caminho("usuario/AppData/Roaming/FerramentaNpm"),
        // Outra grafia da mesma pasta (maiúsculas, barra no fim).
        PathBuf::from(format!(
            "{}\\",
            arv.caminho("usuario/AppData/Roaming/Suite/ferramentas")
                .to_string_lossy()
                .to_uppercase()
        )),
    ];
    let sistema = Falso::com_path(Vec::new(), Some(path));
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
    let item = achar(&s.itens, "restos_programas").unwrap();
    assert_eq!(item.nome, "Possíveis restos de programas");
}

#[test]
fn resto_de_programa_com_executavel_ou_script_nao_e_listado() {
    let arv = Arvore::nova();
    for (pasta, arquivo) in [
        ("ComCmd", "ComCmd/atalho.cmd"),
        ("ComExe", "ComExe/fundo/mais/app.EXE"),
        ("ComBat", "ComBat/roda.bat"),
        ("ComPs", "ComPs/roda.ps1"),
        ("ComDll", "ComDll/lib.dll"),
    ] {
        arv.arquivo(
            &format!("usuario/AppData/Roaming/{pasta}/dados.bin"),
            2 * MIB,
        );
        arv.arquivo(&format!("usuario/AppData/Roaming/{arquivo}"), 10);
    }
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

#[test]
fn sem_conseguir_ler_o_path_nao_lista_nenhum_resto() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    let sistema = Falso::com_path(Vec::new(), None);
    let s = rodar(&arv, sistema.as_ref(), futuro());
    // Só o aviso: sem pastas, sem tamanho e sem ação.
    so_o_aviso_de_restos(&s);
    assert!(!achar(&s.itens, "restos_programas").unwrap().vem_marcado);
    // Com o PATH legível, a mesma pasta aparece.
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

// --- Lista de programas instalados ---

/// Um programa em `Local\Programs`, com dados de mesmo nome em `Roaming`, e uma
/// pasta que sobrou de outro.
#[cfg(windows)]
fn arvore_com_programa_do_usuario() -> Arvore {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Local/Programs/ProgTeste/leia.txt", 10);
    arv.arquivo("usuario/AppData/Roaming/ProgTeste/dados.bin", 2 * MIB);
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    arv
}

fn so_o_aviso_de_restos(s: &Saida) {
    let item = achar(&s.itens, "restos_programas").expect("aviso");
    assert_eq!(item.grupo, Grupo::SoParaSaber);
    assert_eq!(item.explicacao, AVISO_DE_RESTOS);
    assert!(item.sub_itens.is_empty() && item.acao.is_none() && item.destino.is_none());
    assert_eq!((item.tamanho_bytes, item.quantidade_arquivos), (0, 0));
}

/// Leva `Local` para `destino` e deixa um atalho no lugar.
#[cfg(windows)]
fn mover_local(arv: &Arvore, destino: &str) {
    let local = arv.caminho("usuario/AppData/Local");
    let destino = arv.caminho(destino);
    fs::create_dir_all(destino.parent().unwrap()).unwrap();
    fs::rename(&local, &destino).unwrap();
    assert!(criar_junction(&local, &destino));
}

#[cfg(windows)]
#[test]
fn restos_com_local_em_outro_nome_so_avisa() {
    let arv = arvore_com_programa_do_usuario();
    mover_local(&arv, "guardado/OutroNome");
    so_o_aviso_de_restos(&rodar(&arv, Falso::novo().as_ref(), futuro()));
}

#[cfg(windows)]
#[test]
fn restos_com_local_no_lugar_ou_movida_com_o_mesmo_nome() {
    let arv = arvore_com_programa_do_usuario();
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
    mover_local(&arv, "guardado/Local");
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

#[cfg(windows)]
#[test]
fn restos_conta_o_nome_de_atalho_na_pasta_de_programas() {
    let arv = arvore_com_programa_do_usuario();
    let programa = arv.caminho("usuario/AppData/Local/Programs/ProgTeste");
    let destino = arv.caminho("guardado/versao1");
    fs::create_dir_all(arv.caminho("guardado")).unwrap();
    fs::rename(&programa, &destino).unwrap();
    assert!(criar_junction(&programa, &destino));
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

#[test]
fn restos_com_pasta_de_programas_ilegivel_so_avisa() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    // Sem `Local\Programs` nem `Program Files`: normal.
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
    // Existe e não dá para listar (aqui, um arquivo no lugar da pasta).
    arv.arquivo("usuario/AppData/Local/Programs", 10);
    so_o_aviso_de_restos(&rodar(&arv, Falso::novo().as_ref(), futuro()));
}

#[test]
fn restos_com_lista_do_windows_incompleta_so_avisa() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    let sistema = Falso::novo();
    sistema.programas_incompletos.store(true, Ordering::Relaxed);
    so_o_aviso_de_restos(&rodar(&arv, sistema.as_ref(), futuro()));
}

fn restos_com_raizes(raizes: &Raizes) -> Saida {
    let cancelar = AtomicBool::new(false);
    match analisar(raizes, Falso::novo().as_ref(), futuro(), &cancelar, |_| {}) {
        Ok(saida) => saida,
        Err(_) => panic!("a análise não devia ser cancelada"),
    }
}

#[test]
fn restos_sem_a_pasta_principal_de_programas_so_avisa() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    let mut raizes = arv.raizes();
    raizes.sem_program_files = true;
    so_o_aviso_de_restos(&restos_com_raizes(&raizes));
}

#[test]
fn restos_soma_a_pasta_de_programas_informada_a_fixa() {
    let arv = Arvore::nova();
    for nome in ["NaFixa", "NaOutra", "SoDados"] {
        arv.arquivo(
            &format!("usuario/AppData/Roaming/{nome}/dados.bin"),
            2 * MIB,
        );
    }
    arv.pasta("usuario/AppData/Local/Programs/NaFixa");
    arv.pasta("outro/Apps/NaOutra");
    let mut raizes = arv.raizes();

    raizes.programas_do_usuario = Some(arv.caminho("outro/Apps"));
    let s = restos_com_raizes(&raizes);
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);

    // A mesma pasta fixa, ou uma que ainda não existe: sem aviso.
    for informada in ["usuario/AppData/Local/Programs", "nao-criada"] {
        raizes.programas_do_usuario = Some(arv.caminho(informada));
        let mut nomes = nomes_dos_restos(&restos_com_raizes(&raizes));
        nomes.sort();
        assert_eq!(nomes, vec!["NaOutra".to_string(), "SoDados".to_string()]);
    }

    // Existe e não dá para listar.
    arv.arquivo("ilegivel", 10);
    raizes.programas_do_usuario = Some(arv.caminho("ilegivel"));
    so_o_aviso_de_restos(&restos_com_raizes(&raizes));
}

// --- Parte A da Tarefa 5: PATH normalizado, processos e extensões ---

/// Nome curto 8.3 de uma pasta, se o volume gera. `None` quando não gera.
#[cfg(windows)]
fn nome_curto(pasta: &Path) -> Option<PathBuf> {
    let saida = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "(New-Object -ComObject Scripting.FileSystemObject).GetFolder('{}').ShortPath",
                pasta.to_string_lossy()
            ),
        ])
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&saida.stdout).trim().to_string();
    (!t.is_empty() && t.to_lowercase() != pasta.to_string_lossy().to_lowercase())
        .then(|| PathBuf::from(t))
}

#[test]
fn path_com_ponto_ponto_nao_deixa_a_pasta_aparecer_como_resto() {
    let arv = Arvore::nova();
    arv.arquivo(
        "usuario/AppData/Roaming/FerramentaDoPath/dados.bin",
        2 * MIB,
    );
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    arv.pasta("usuario/AppData/Roaming/Outra");
    // `Outra\..\FerramentaDoPath` é a mesma pasta.
    let entrada = arv
        .caminho("usuario/AppData/Roaming/Outra")
        .join("..")
        .join("FerramentaDoPath");
    let sistema = Falso::com_path(Vec::new(), Some(vec![entrada]));
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

#[test]
fn path_com_pasta_que_ja_nao_existe_e_com_ponto_ponto_continua_valendo() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/Suite/dados.bin", 2 * MIB);
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    // A pasta do PATH dentro de `Suite` não existe (mais): só vale o texto.
    let entrada = arv
        .caminho("usuario/AppData/Roaming/Suite")
        .join("bin")
        .join("..")
        .join("ferramentas");
    let sistema = Falso::com_path(Vec::new(), Some(vec![entrada]));
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

#[cfg(windows)]
#[test]
fn path_com_nome_curto_8_3_nao_deixa_a_pasta_aparecer_como_resto() {
    let arv = Arvore::nova();
    let pasta = arv.pasta("usuario/AppData/Roaming/FerramentaComNomeBemLongo");
    arv.arquivo(
        "usuario/AppData/Roaming/FerramentaComNomeBemLongo/dados.bin",
        2 * MIB,
    );
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    let Some(curto) = nome_curto(&pasta) else {
        // O volume do teste não gera nomes 8.3: não há o que provar aqui.
        eprintln!("volume sem nomes 8.3; teste pulado");
        return;
    };
    assert_ne!(curto, pasta);
    let sistema = Falso::com_path(Vec::new(), Some(vec![curto]));
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
}

#[test]
fn programa_portatil_aberto_com_pasta_so_de_dados_nao_aparece_como_resto() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/PortatilXyz/dados.bin", 2 * MIB);
    arv.arquivo("usuario/AppData/Roaming/DadosSoltos/dados.bin", 2 * MIB);
    arv.arquivo("usuario/AppData/Roaming/Sobra/dados.bin", 2 * MIB);
    let sistema = Falso::novo();
    // Por nome: `portatilxyz.exe` roda de outro lugar.
    sistema.abrir_em(
        "PortatilXyz.exe",
        &arv.caminho("usuario/Downloads/portatil/p.exe"),
    );
    // Por pasta: o programa roda de dentro da pasta (o executável já não está
    // na listagem, por exemplo porque foi movido depois).
    sistema.abrir_em(
        "outronome.exe",
        &arv.caminho("usuario/AppData/Roaming/DadosSoltos/bin/outronome.exe"),
    );
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["Sobra".to_string()]);
    // Fechados, os três voltam a ser possíveis restos.
    sistema.fechar_tudo();
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s).len(), 3);
}

#[test]
fn nao_dar_para_listar_processos_bloqueia_restos_e_navegador() {
    let arv = arvore_completa();
    arv.arquivo("usuario/AppData/Roaming/Sobra/dados.bin", 2 * MIB);
    let sistema = Falso::novo();
    sistema.falhar_processos(true);
    let s = rodar(&arv, sistema.as_ref(), futuro());
    let restos = achar(&s.itens, "restos_programas").expect("listado, mas bloqueado");
    assert_eq!(
        restos.bloqueio.as_ref().map(|b| b.codigo),
        Some(CodigoBloqueio::ProgramaEmUso)
    );
    assert_eq!(restos.estado, EstadoItem::Bloqueado);
    let chrome = achar(&s.itens, "cache_chrome").unwrap();
    assert_eq!(
        chrome.bloqueio.as_ref().map(|b| b.codigo),
        Some(CodigoBloqueio::NavegadorAberto),
        "sem saber se o navegador está aberto, vale como aberto"
    );
    assert!(s.itens.iter().all(Item::invariantes_ok));
}

#[test]
fn verificar_item_ve_programa_passar_a_usar_a_pasta_de_resto() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/Sobra/dados.bin", 3 * MIB);
    arv.arquivo("usuario/AppData/Roaming/OutraSobra/dados.bin", 2 * MIB);
    let sistema = Falso::novo();
    let (m, analise) = analisar_com_motor(&arv, sistema.clone());
    let id = analise.analise_id.clone();
    let restos = achar(&analise.itens, "restos_programas").unwrap();
    assert_eq!(restos.sub_itens.len(), 2);
    assert!(restos.sub_itens.iter().all(|x| x.bloqueio.is_none()));

    // `sobra` é a maior: sub-item 01. Um programa aberto passa a usá-la.
    sistema.abrir("sobra.exe");
    let item = m
        .verificar_item(&id, &CodigoItem("restos_programas".into()))
        .unwrap();
    assert_eq!(item.bloqueio, None);
    let por_nome = |n: &str| item.sub_itens.iter().find(|x| x.nome == n).unwrap();
    assert_eq!(
        por_nome("Sobra").bloqueio.as_ref().map(|b| b.codigo),
        Some(CodigoBloqueio::ProgramaEmUso)
    );
    assert_eq!(por_nome("OutraSobra").bloqueio, None);

    // Fechado de novo: sai o bloqueio.
    sistema.fechar_tudo();
    let item = m
        .verificar_item(&id, &CodigoItem("restos_programas_01".into()))
        .unwrap();
    assert!(item.sub_itens.iter().all(|x| x.bloqueio.is_none()));

    // Sem conseguir listar: o item inteiro fica bloqueado.
    sistema.falhar_processos(true);
    let item = m
        .verificar_item(&id, &CodigoItem("restos_programas".into()))
        .unwrap();
    assert_eq!(
        item.bloqueio.as_ref().map(|b| b.codigo),
        Some(CodigoBloqueio::ProgramaEmUso)
    );
    assert!(m.resultado_analise(&id).unwrap().invariantes_ok());
}

#[test]
fn novas_extensoes_tambem_tiram_a_pasta_dos_restos() {
    let arv = Arvore::nova();
    for ext in [
        "com", "jar", "vbs", "msi", "lnk", "sys", "node", "psm1", "JAR",
    ] {
        arv.arquivo(
            &format!("usuario/AppData/Roaming/Com_{ext}/dados.bin"),
            2 * MIB,
        );
        arv.arquivo(
            &format!("usuario/AppData/Roaming/Com_{ext}/fundo/algo.{ext}"),
            10,
        );
    }
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    arv.arquivo("usuario/AppData/Roaming/SoTexto/dados.txt", 2 * MIB);
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    let mut nomes = nomes_dos_restos(&s);
    nomes.sort();
    assert_eq!(nomes, vec!["SoDados".to_string(), "SoTexto".to_string()]);
}

#[cfg(windows)]
#[test]
fn resto_de_programa_e_download_com_parte_ilegivel_ficam_de_fora() {
    let arv = Arvore::nova();
    arv.arquivo("usuario/AppData/Roaming/Parcial/livre/dados.bin", 2 * MIB);
    let negada = arv.pasta("usuario/AppData/Roaming/Parcial/negada");
    arv.arquivo("usuario/AppData/Roaming/Parcial/negada/x.bin", 10);
    arv.arquivo("usuario/AppData/Roaming/SoDados/dados.bin", 2 * MIB);
    arv.arquivo("usuario/Downloads/pasta_parcial/livre.bin", 100);
    let negada_dl = arv.pasta("usuario/Downloads/pasta_parcial/negada");
    arv.arquivo("usuario/Downloads/pasta_parcial/negada/y.bin", 10);
    arv.arquivo("usuario/Downloads/velho.bin", 100);
    let Some(_g1) = Negar::novo(&negada) else {
        eprintln!("sem como negar leitura aqui; teste pulado");
        return;
    };
    let Some(_g2) = Negar::novo(&negada_dl) else {
        eprintln!("sem como negar leitura aqui; teste pulado");
        return;
    };
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert_eq!(nomes_dos_restos(&s), vec!["SoDados".to_string()]);
    let dl = achar(&s.itens, "downloads_antigos").expect("o arquivo solto continua");
    let nomes: Vec<&str> = dl.sub_itens.iter().map(|x| x.nome.as_str()).collect();
    assert_eq!(nomes, vec!["velho.bin"]);
}

fn projeto_js(arv: &Arvore, nome: &str) {
    arv.arquivo(&format!("usuario/Documents/{nome}/package.json"), 20);
    arv.arquivo(
        &format!("usuario/Documents/{nome}/node_modules/m/i.js"),
        2_000,
    );
}

#[test]
fn projeto_com_pasta_funda_demais_nao_conta_como_parado() {
    let arv = Arvore::nova();
    projeto_js(&arv, "js_fundo");
    let recente = arv.arquivo("usuario/Documents/js_fundo/a/b/c/d/e/novo.js", 10);
    let agora = futuro();
    let f = fs::OpenOptions::new().write(true).open(&recente).unwrap();
    f.set_modified(agora - Duration::from_secs(3_600)).unwrap();
    drop(f);
    projeto_js(&arv, "js_raso");
    let sistema = Falso::com_git(Git::Lista(vec!["node_modules".into()]));
    let s = rodar(&arv, sistema.as_ref(), agora);
    let modulos = achar(&s.itens, "node_modules_parados").expect("o projeto raso é listado");
    let nomes: Vec<&str> = modulos.sub_itens.iter().map(|x| x.nome.as_str()).collect();
    assert_eq!(nomes.len(), 1);
    assert!(nomes[0].contains("js_raso"), "{nomes:?}");
}

#[cfg(windows)]
#[test]
fn projeto_com_pasta_ilegivel_nao_conta_como_parado() {
    let arv = Arvore::nova();
    projeto_js(&arv, "js_fechado");
    let negada = arv.pasta("usuario/Documents/js_fechado/privado");
    arv.arquivo("usuario/Documents/js_fechado/privado/x.js", 10);
    let Some(_g) = Negar::novo(&negada) else {
        eprintln!("sem como negar leitura aqui; teste pulado");
        return;
    };
    let sistema = Falso::com_git(Git::Lista(vec!["node_modules".into()]));
    let s = rodar(&arv, sistema.as_ref(), futuro());
    assert!(achar(&s.itens, "node_modules_parados").is_none());
}

#[cfg(windows)]
#[test]
fn bloqueio_agora_usa_a_mesma_regra_da_analise() {
    let arv = Arvore::nova();
    let livre = arv.pasta("livre");
    let negada = arv.pasta("negada");
    arv.arquivo("negada/x.bin", 10);
    let nao_existe = arv.caminho("nao_existe");
    let Some(_g) = Negar::novo(&negada) else {
        eprintln!("sem como negar leitura aqui; teste pulado");
        return;
    };
    let sistema = Falso::novo();
    let verif = |leitura: Vec<PathBuf>| itens::Verif {
        navegador: None,
        leitura,
        ..itens::Verif::default()
    };
    // Um local que não existe e um negado: nada foi medido, então bloqueia.
    let b = itens::bloqueio_agora(
        &verif(vec![nao_existe.clone(), negada.clone()]),
        sistema.as_ref(),
    );
    assert_eq!(b.unwrap().codigo, CodigoBloqueio::SemPermissao);
    // Um legível e um negado: algo foi medido, não bloqueia.
    let b = itens::bloqueio_agora(
        &verif(vec![livre.clone(), negada.clone()]),
        sistema.as_ref(),
    );
    assert!(b.is_none());
    // Só um que não existe: não bloqueia.
    let b = itens::bloqueio_agora(&verif(vec![nao_existe]), sistema.as_ref());
    assert!(b.is_none());
    // E a análise decide igual: um local ausente e um negado => bloqueado.
    let cancelar = AtomicBool::new(false);
    let mut ctx = Contexto::novo(&cancelar, futuro());
    let r = varredura::varrer_varios(&[arv.caminho("nao_existe"), negada], None, &mut ctx);
    assert!(matches!(r, Ok(varredura::Varrido::Negado)));
}

#[test]
fn lixeira_vazia_so_com_desktop_ini_nao_aparece() {
    let arv = Arvore::nova();
    arv.arquivo("$Recycle.Bin/S-1-5-21-1/desktop.ini", 129);
    arv.arquivo("$Recycle.Bin/S-1-5-21-2/DESKTOP.INI", 129);
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    assert!(achar(&s.itens, "lixeira").is_none());

    // Com lixo de verdade, só o lixo entra na conta.
    arv.arquivo("$Recycle.Bin/S-1-5-21-1/lixo.bin", 500);
    let s = rodar(&arv, Falso::novo().as_ref(), futuro());
    let l = achar(&s.itens, "lixeira").unwrap();
    assert_eq!(l.tamanho_bytes, 500);
    assert_eq!(l.quantidade_arquivos, 1);
}

/// Em `cargo test --release` isto prova que o pânico de uma tarefa não derruba
/// o programa (sem `panic = "abort"`): a operação vira `falhou` e a próxima roda.
#[test]
fn panico_numa_tarefa_vira_falhou_e_libera_a_proxima() {
    let arv = arvore_completa();
    let sistema = Falso::novo();
    sistema.panica.store(true, Ordering::Relaxed);
    let m = motor(&arv, sistema.clone());
    let coletor = Arc::new(Coletor::default());
    let id = m.iniciar_analise(coletor.clone()).unwrap().analise_id;
    let eventos = coletor.esperar_final();
    let ultimo = eventos.last().unwrap();
    assert_eq!(ultimo.estado, EstadoOperacao::Falhou);
    assert_eq!(ultimo.erro, Some(CodigoErro::Interno));
    assert_eq!(esperar(&m, &id).unwrap_err().codigo, CodigoErro::Interno);
    assert!(m.operacao_atual().is_none(), "a operação foi liberada");

    sistema.panica.store(false, Ordering::Relaxed);
    let coletor2 = Arc::new(Coletor::default());
    let id2 = m.iniciar_analise(coletor2.clone()).unwrap().analise_id;
    let analise = esperar(&m, &id2).unwrap();
    coletor2.esperar_final();
    assert!(analise.invariantes_ok());
    assert!(!analise.itens.is_empty());
}

#[cfg(feature = "raiz-de-teste")]
mod raiz_de_teste {
    use super::*;
    use crate::analise::raizes::{
        raizes_do_ambiente, ErroRaizes, ARGUMENTO_RAIZ_DE_TESTE, VARIAVEL_RAIZ_DE_TESTE,
    };

    fn texto(p: &Path) -> String {
        p.to_string_lossy().into_owned()
    }

    #[test]
    fn argumento_vence_a_variavel() {
        let a = Arvore::nova();
        let b = Arvore::nova();
        let r = raizes_do_ambiente(
            [ARGUMENTO_RAIZ_DE_TESTE.to_string(), texto(a.raiz())],
            Some(texto(b.raiz())),
        )
        .unwrap();
        assert_eq!(r.disco, a.raiz());
    }

    #[test]
    fn variavel_serve_quando_nao_ha_argumento() {
        let a = Arvore::nova();
        let r = raizes_do_ambiente(Vec::<String>::new(), Some(texto(a.raiz()))).unwrap();
        assert_eq!(r.disco, a.raiz());
    }

    #[test]
    fn sem_raiz_de_teste_aborta() {
        assert_eq!(
            raizes_do_ambiente(Vec::<String>::new(), None).unwrap_err(),
            ErroRaizes::RaizDeTesteAusente
        );
        assert_eq!(
            raizes_do_ambiente([ARGUMENTO_RAIZ_DE_TESTE.to_string()], None).unwrap_err(),
            ErroRaizes::RaizDeTesteAusente
        );
        assert_eq!(
            raizes_do_ambiente(Vec::<String>::new(), Some(String::new())).unwrap_err(),
            ErroRaizes::RaizDeTesteAusente
        );
    }

    #[test]
    fn pasta_que_nao_existe_aborta() {
        let a = Arvore::nova();
        let falta = texto(&a.caminho("nao_existe"));
        assert_eq!(
            raizes_do_ambiente([ARGUMENTO_RAIZ_DE_TESTE.to_string(), falta], None).unwrap_err(),
            ErroRaizes::RaizDeTesteInvalida
        );
        let _ = VARIAVEL_RAIZ_DE_TESTE;
    }
}

// ---------------------------------------------------------------------------
// As perguntas ao Git só leem
// ---------------------------------------------------------------------------

fn git_no(pasta: &Path, args: &[&str]) -> String {
    let s = Command::new("git")
        .arg("-C")
        .arg(pasta)
        .args(args)
        .output()
        .unwrap();
    assert!(s.status.success(), "git {args:?}: {s:?}");
    String::from_utf8_lossy(&s.stdout).trim().to_string()
}

#[test]
fn caso12_perguntas_ao_git_so_leem() {
    if !git_disponivel() {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none(), "CI sem git");
        eprintln!("git não encontrado; teste pulado");
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    let marcador = temp.path().join("marcador.txt");
    fs::create_dir_all(projeto.join("node_modules")).unwrap();
    fs::write(projeto.join("node_modules/a.js"), "a").unwrap();
    fs::write(projeto.join(".gitignore"), "node_modules/\n").unwrap();
    git_init(&projeto);
    git_no(&projeto, &["add", ".gitignore"]);
    let objeto = git_no(&projeto, &["rev-parse", ":.gitignore"]);
    git_no(&projeto, &["update-index", "--skip-worktree", ".gitignore"]);
    fs::remove_file(projeto.join(".gitignore")).unwrap();
    let solto = projeto
        .join(".git/objects")
        .join(&objeto[..2])
        .join(&objeto[2..]);
    // O Git grava o objeto como só leitura.
    let mut permissao = fs::metadata(&solto).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissao.set_readonly(false);
    fs::set_permissions(&solto, permissao).unwrap();
    fs::remove_file(&solto).unwrap();
    let alvo = marcador.to_string_lossy().replace('\\', "/");
    let ssh = format!("echo x > '{alvo}' #");
    for (chave, valor) in [
        ("core.repositoryformatversion", "1"),
        ("core.sshCommand", ssh.as_str()),
        ("remote.origin.url", "ssh://exemplo.invalid/x"),
        ("remote.origin.promisor", "true"),
        ("remote.origin.partialclonefilter", "blob:none"),
        ("extensions.partialClone", "origin"),
    ] {
        git_no(&projeto, &["config", chave, valor]);
    }

    // Controle: sem as travas, o projeto de teste cria o marcador.
    let _ = Command::new("git")
        .arg("-C")
        .arg(&projeto)
        .args(["check-ignore", "-q", "--", "node_modules"])
        .output()
        .unwrap();
    assert!(marcador.exists(), "o projeto de teste não está armado");
    fs::remove_file(&marcador).unwrap();

    git_ignora_real(&projeto, "node_modules");
    assert!(!marcador.exists(), "check-ignore criou o marcador");
    sistema::git_versionados_real(&projeto, "node_modules");
    assert!(!marcador.exists(), "ls-files criou o marcador");
}

/// Projeto com `node_modules/` no `.gitignore`, em `pasta`.
fn projeto_com_modulos(pasta: &Path) {
    fs::create_dir_all(pasta.join("node_modules")).unwrap();
    fs::write(pasta.join("node_modules/a.js"), "a").unwrap();
    fs::write(pasta.join(".gitignore"), "node_modules/\n").unwrap();
}

/// (ignorada, versionada) segundo o app.
fn respostas(projeto: &Path, alvo: &str) -> (bool, Option<bool>) {
    (
        git_ignora_real(projeto, alvo),
        sistema::git_versionados_real(projeto, alvo),
    )
}

#[test]
fn caso12_git_responde_ignorada_e_versionada() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    assert_eq!(respostas(&projeto, "node_modules"), (true, Some(false)));
    fs::create_dir(projeto.join("bin")).unwrap();
    assert_eq!(respostas(&projeto, "bin"), (false, Some(false)));
    git_no(&projeto, &["add", "-f", "node_modules/a.js"]);
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
    // No Windows, a mesma pasta com outras maiúsculas.
    if cfg!(windows) {
        assert_eq!(
            sistema::git_versionados_real(&projeto, "Node_Modules"),
            Some(true)
        );
    }
}

#[test]
fn caso12_git_em_subpasta_de_repositorio_maior() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let raiz = temp.path().join("repo [1]");
    let projeto = raiz.join("apps/site");
    projeto_com_modulos(&projeto);
    fs::remove_file(projeto.join(".gitignore")).unwrap();
    fs::write(raiz.join(".gitignore"), "apps/site/node_modules/\n").unwrap();
    git_init(&raiz);
    assert_eq!(respostas(&projeto, "node_modules"), (true, Some(false)));
    git_no(&raiz, &["add", "-f", "apps/site/node_modules/a.js"]);
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
}

#[test]
fn caso12_git_com_indice_dividido_nao_sabe() {
    precisa_de_git!();
    for (versao, sem_soma) in [("2", "false"), ("2", "true"), ("4", "false"), ("4", "true")] {
        let temp = tempfile::tempdir().unwrap();
        let projeto = temp.path().join("projeto");
        projeto_com_modulos(&projeto);
        git_init(&projeto);
        git_no(&projeto, &["config", "index.skipHash", sem_soma]);
        git_no(&projeto, &["add", "-f", "node_modules/a.js"]);
        git_no(&projeto, &["update-index", "--index-version", versao]);
        git_no(&projeto, &["update-index", "--split-index"]);
        let caso = format!("versão {versao}, skipHash {sem_soma}");
        assert_eq!(respostas(&projeto, "node_modules"), (false, None), "{caso}");
        // Mudar a configuração depois de dividir não muda a resposta.
        git_no(&projeto, &["config", "index.skipHash", "false"]);
        git_no(&projeto, &["add", ".gitignore"]);
        assert_ne!(respostas(&projeto, "node_modules").1, Some(false), "{caso}");
    }
}

/// Zeros de qualquer posição até o fim: "não sei" ou "versiona".
#[test]
fn caso12_git_indice_com_final_zerado() {
    precisa_de_git!();
    for (versao, sem_soma) in [("2", "false"), ("2", "true"), ("4", "false"), ("4", "true")] {
        let temp = tempfile::tempdir().unwrap();
        let projeto = temp.path().join("projeto");
        fs::create_dir_all(projeto.join("node_modules")).unwrap();
        for i in 0..20 {
            fs::write(projeto.join(format!("a{i:02}.txt")), "a").unwrap();
        }
        fs::write(projeto.join("node_modules/guardado.js"), "g").unwrap();
        // Sem o `read-tree` do `git_init`: o índice fica sem extensões.
        git_no(&projeto, &["init", "-q"]);
        git_no(&projeto, &["config", "index.skipHash", sem_soma]);
        git_no(&projeto, &["add", "-f", "."]);
        git_no(&projeto, &["update-index", "--index-version", versao]);
        let indice = projeto.join(".git").join("index");
        let inteiro = fs::read(&indice).unwrap();
        for n in 0..inteiro.len() {
            let mut zerado = inteiro.clone();
            zerado[n..].fill(0);
            fs::write(&indice, &zerado).unwrap();
            // Recusado antes de chamar o Git já é "não sei".
            if sistema::raiz_do_repositorio(&projeto, "node_modules").is_none() {
                continue;
            }
            assert_ne!(
                sistema::git_versionados_real(&projeto, "node_modules"),
                Some(false),
                "versão {versao}, skipHash {sem_soma}, zerado de {n} em diante"
            );
        }
        fs::write(&indice, &inteiro).unwrap();
        assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
    }
}

/// Sem a soma, um índice bom com nome de 4095 bytes ou mais e com marcas
/// extras continua aceito.
#[test]
fn caso12_git_indice_sem_soma_com_nome_longo_e_marcas_extras() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    git_no(&projeto, &["config", "index.skipHash", "true"]);
    git_no(&projeto, &["add", "-f", "node_modules/a.js"]);
    fs::write(projeto.join("nova.txt"), "n").unwrap();
    git_no(&projeto, &["add", "-N", "nova.txt"]);
    git_no(
        &projeto,
        &["update-index", "--skip-worktree", "node_modules/a.js"],
    );
    let soma = git_no(&projeto, &["hash-object", "-w", "node_modules/a.js"]);
    let longo = format!("node_modules/{}f.js", "aaaaaaaaa/".repeat(450));
    let entrada = format!("100644,{soma},{longo}");
    git_no(
        &projeto,
        &["update-index", "--add", "--cacheinfo", &entrada],
    );
    for versao in ["3", "4"] {
        git_no(&projeto, &["update-index", "--index-version", versao]);
        assert!(
            sistema::raiz_do_repositorio(&projeto, "node_modules").is_some(),
            "versão {versao}"
        );
        assert_eq!(
            sistema::git_versionados_real(&projeto, "node_modules"),
            Some(true),
            "versão {versao}"
        );
    }
}

#[test]
fn caso12_git_indice_conferido() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    git_no(&projeto, &["add", "-f", ".gitignore", "node_modules/a.js"]);
    let indice = projeto.join(".git").join("index");
    let inteiro = fs::read(&indice).unwrap();
    for n in (12..inteiro.len()).step_by(4) {
        fs::write(&indice, &inteiro[..n]).unwrap();
        assert_ne!(
            sistema::git_versionados_real(&projeto, "node_modules"),
            Some(false),
            "cortado em {n} de {}",
            inteiro.len()
        );
    }
    fs::write(&indice, &inteiro).unwrap();
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
}

/// `git read-tree` grava as datas zeradas; um índice cortado nesse trecho
/// termina em zeros.
#[test]
fn caso12_git_indice_de_read_tree() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    git_no(&projeto, &["add", "-f", ".gitignore", "node_modules/a.js"]);
    git_no(
        &projeto,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "t",
        ],
    );
    git_no(&projeto, &["read-tree", "HEAD"]);
    let indice = projeto.join(".git").join("index");
    let inteiro = fs::read(&indice).unwrap();
    for n in 12..inteiro.len() {
        // Só os cortes que terminam em zeros: os outros não batem a soma.
        if !inteiro[..n].ends_with(&[0; 20]) {
            continue;
        }
        fs::write(&indice, &inteiro[..n]).unwrap();
        assert_ne!(
            sistema::git_versionados_real(&projeto, "node_modules"),
            Some(false),
            "cortado em {n} de {}",
            inteiro.len()
        );
    }
    fs::write(&indice, &inteiro).unwrap();
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
}

/// Com `index.skipHash` o Git grava zeros no lugar da soma do índice.
#[test]
fn caso12_git_indice_skiphash() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    git_no(&projeto, &["config", "index.skipHash", "true"]);
    assert_eq!(respostas(&projeto, "node_modules"), (true, Some(false)));
    git_no(&projeto, &["add", "-f", "node_modules/a.js"]);
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
    // Versão 4 do índice (nomes abreviados), também sem a soma.
    git_no(&projeto, &["update-index", "--index-version", "4"]);
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(true)));
}

#[test]
fn caso12_git_sem_indice_ou_com_git_fora_do_comum_nao_sabe() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    fs::remove_file(projeto.join(".git/index")).unwrap();
    assert_eq!(respostas(&projeto, "node_modules"), (false, None));

    // `.git` em arquivo, como em worktree e submódulo.
    let outro = temp.path().join("outro");
    projeto_com_modulos(&outro);
    git_init(&outro);
    fs::rename(outro.join(".git"), temp.path().join("guardado")).unwrap();
    fs::write(outro.join(".git"), "gitdir: ../guardado\n").unwrap();
    assert_eq!(respostas(&outro, "node_modules"), (false, None));
}

#[cfg(windows)]
#[test]
fn caso12_git_com_atalho_no_caminho_nao_sabe() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    let fora = temp.path().join("fora");
    fs::create_dir(&fora).unwrap();
    projeto_com_modulos(&projeto);
    git_init(&projeto);
    let juntar = |atalho: &Path, destino: &Path| {
        let st = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(atalho)
            .arg(destino)
            .output()
            .unwrap();
        assert!(st.status.success(), "{st:?}");
    };

    // `.gitignore` que é atalho.
    fs::remove_file(projeto.join(".gitignore")).unwrap();
    juntar(&projeto.join(".gitignore"), &fora);
    assert_eq!(respostas(&projeto, "node_modules"), (false, None));
    fs::remove_dir(projeto.join(".gitignore")).unwrap();
    assert_eq!(respostas(&projeto, "node_modules"), (false, Some(false)));

    // Índice que é atalho: criar atalho de arquivo exige permissão, que a CI tem.
    let indice = projeto.join(".git/index");
    fs::rename(&indice, fora.join("index")).unwrap();
    match std::os::windows::fs::symlink_file(fora.join("index"), &indice) {
        Ok(()) => assert_eq!(respostas(&projeto, "node_modules"), (false, None)),
        Err(e) => assert!(std::env::var_os("GITHUB_ACTIONS").is_none(), "{e}"),
    }

    // `.git` que é atalho.
    let _ = fs::remove_file(&indice);
    fs::rename(fora.join("index"), &indice).unwrap();
    fs::rename(projeto.join(".git"), fora.join("git")).unwrap();
    juntar(&projeto.join(".git"), &fora.join("git"));
    assert_eq!(respostas(&projeto, "node_modules"), (false, None));
    fs::remove_dir(projeto.join(".git")).unwrap();
}

#[test]
fn caso12_git_nao_usa_a_configuracao_do_projeto() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto);
    fs::remove_file(projeto.join(".gitignore")).unwrap();
    git_init(&projeto);
    let regras = temp.path().join("regras");
    fs::write(&regras, "node_modules/\n").unwrap();
    let regras = regras.to_string_lossy().replace('\\', "/");
    let incluido = temp.path().join("incluido");
    fs::write(&incluido, format!("[core]\n\texcludesFile = {regras}\n")).unwrap();
    let incluido = incluido.to_string_lossy().replace('\\', "/");

    for (chave, valor) in [("core.excludesFile", &regras), ("include.path", &incluido)] {
        git_no(&projeto, &["config", chave, valor]);
        // Controle: para o Git comum, a configuração muda a resposta.
        git_no(&projeto, &["check-ignore", "-q", "--", "node_modules"]);
        assert!(!git_ignora_real(&projeto, "node_modules"), "{chave}");
        git_no(&projeto, &["config", "--unset", chave]);
    }
}

/// Renomeia a pasta mudando só as maiúsculas.
#[cfg(windows)]
fn renomear(de: &Path, para: &Path) {
    let meio = de.with_file_name("renomeando");
    fs::rename(de, &meio).unwrap();
    fs::rename(&meio, para).unwrap();
}

#[cfg(windows)]
#[test]
fn caso12_git_com_pasta_acima_em_outras_maiusculas() {
    precisa_de_git!();
    for (no_indice, no_disco) in [("Apps", "apps"), ("Área [1] do Zé", "área [1] do zé")] {
        let temp = tempfile::tempdir().unwrap();
        let raiz = temp.path().join("repo");
        let antes = raiz.join(no_indice);
        projeto_com_modulos(&antes.join("site"));
        git_init(&raiz);
        let projeto = antes.join("site");
        // Controle: sem nada versionado, o Git ignora.
        assert_eq!(respostas(&projeto, "node_modules"), (true, Some(false)));
        git_no(&projeto, &["add", "-f", "node_modules/a.js"]);
        renomear(&antes, &raiz.join(no_disco));
        let projeto = raiz.join(no_disco).join("site");
        assert_eq!(
            respostas(&projeto, "node_modules"),
            (false, Some(true)),
            "{no_disco}"
        );
    }
}

#[cfg(windows)]
#[test]
fn caso12_git_com_juncao_entre_o_projeto_e_a_raiz_nao_sabe() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let raiz = temp.path().join("repo");
    let fora = temp.path().join("fora");
    projeto_com_modulos(&fora.join("site"));
    fs::create_dir(&raiz).unwrap();
    git_init(&raiz);
    let st = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(raiz.join("apps"))
        .arg(&fora)
        .output()
        .unwrap();
    assert!(st.status.success(), "{st:?}");
    assert_eq!(
        respostas(&raiz.join("apps/site"), "node_modules"),
        (false, None)
    );
    fs::remove_dir(raiz.join("apps")).unwrap();
}

#[cfg(windows)]
#[test]
fn caso12_git_com_indice_esparso_nao_sabe() {
    precisa_de_git!();
    let temp = tempfile::tempdir().unwrap();
    let projeto = temp.path().join("projeto");
    projeto_com_modulos(&projeto.join("apps"));
    fs::create_dir(projeto.join("src")).unwrap();
    fs::write(projeto.join("src/b.js"), "b").unwrap();
    git_init(&projeto);
    git_no(
        &projeto,
        &[
            "add",
            "-f",
            "apps/node_modules/a.js",
            "apps/.gitignore",
            "src/b.js",
        ],
    );
    git_no(
        &projeto,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t.invalid",
            "commit",
            "-qm",
            "t",
        ],
    );
    git_no(
        &projeto,
        &["sparse-checkout", "init", "--cone", "--sparse-index"],
    );
    git_no(&projeto, &["sparse-checkout", "set", "src"]);
    // A pasta fica recolhida no índice, e o arquivo continua no disco.
    assert!(git_no(&projeto, &["ls-files", "--sparse"])
        .lines()
        .any(|l| l == "apps/"));
    projeto_com_modulos(&projeto.join("apps"));

    let deste_processo = format!("varrebit-git-{}-", std::process::id());
    let temporarias = || -> Vec<PathBuf> {
        fs::read_dir(std::env::temp_dir())
            .unwrap()
            .filter_map(|i| i.ok())
            .filter(|i| i.file_name().to_string_lossy().starts_with(&deste_processo))
            .map(|i| i.path())
            .collect()
    };
    assert_eq!(respostas(&projeto, "apps/node_modules"), (false, None));
    // As de outros testes em paralelo somem sozinhas; as que sobrassem, não.
    let mut restam = temporarias();
    let fim = Instant::now() + Duration::from_secs(30);
    while !restam.is_empty() && Instant::now() < fim {
        std::thread::sleep(Duration::from_millis(50));
        restam.retain(|p| p.exists());
    }
    assert!(restam.is_empty(), "{restam:?}");
}

#[test]
fn a_atualizacao_e_as_operacoes_nao_rodam_juntas() {
    let arv = arvore_completa();
    let (m, analise) = analisar_com_motor(&arv, Falso::novo());

    let Ok(reserva) = m.reservar_atualizacao() else {
        panic!("motor livre");
    };
    let codigo = |e: ErroContrato| e.codigo;
    let ocupado = CodigoErro::AtualizacaoEmAndamento;
    assert_eq!(
        m.iniciar_analise(Arc::new(Coletor::default()))
            .map_err(codigo)
            .err(),
        Some(ocupado)
    );
    assert_eq!(m.religar_hibernacao().map_err(codigo).err(), Some(ocupado));
    // Pedido válido de verdade, para a recusa ser a da atualização.
    let codigos = vec![CodigoItem("cache_npm".into())];
    let previa = m
        .previa_limpeza(&crate::contrato::PedidoPrevia {
            analise_id: analise.analise_id.clone(),
            codigos: codigos.clone(),
        })
        .expect("prévia");
    let pedido = PedidoLimpeza {
        analise_id: analise.analise_id.clone(),
        previa_id: previa.previa_id,
        codigos,
        confirmacao: crate::contrato::Confirmacao {
            confirmado: true,
            bytes_exibidos: previa.bytes_total,
        },
    };
    assert_eq!(
        m.limpar(&pedido, Arc::new(Coletor::default()))
            .map_err(codigo)
            .err(),
        Some(ocupado)
    );
    assert_eq!(
        m.reservar_atualizacao().map_err(codigo).err(),
        Some(ocupado)
    );

    // Soltou a reserva: tudo volta a funcionar.
    drop(reserva);
    assert!(m.iniciar_analise(Arc::new(Coletor::default())).is_ok());
    assert_eq!(
        m.reservar_atualizacao().map_err(codigo).err(),
        Some(CodigoErro::AtualizacaoBloqueadaPorOperacao)
    );
}
