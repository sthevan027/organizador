//! Testes do ajudante.
//!
//! O que tem efeito de verdade no sistema (Windows\Temp, DISM, hibernação)
//! fica em `reais`, marcado `#[ignore]` e só roda na CI (GitHub, máquina
//! descartável e já com administrador). O pedido de permissão (UAC) de verdade
//! não é testado: o pedido, a negação e o "o app segue" são cobertos com um
//! dublê do lançador.

use super::cliente::{AdminDoAjudante, Lancador, Lancamento};
use super::*;
use crate::analise::limpeza::Admin;
use crate::analise::limpeza::FalhaAdmin;
use std::cell::{Cell, RefCell};
use std::fs;
use std::sync::{Arc, Mutex};

const DIA: Duration = Duration::from_secs(24 * 60 * 60);

// ---------------------------------------------------------------------------
// Dublê do Windows do lado do ajudante
// ---------------------------------------------------------------------------

type GanchoDeTeste = Box<dyn Fn(&Path)>;

struct Dub {
    elevado: bool,
    bases: Bases,
    agora: SystemTime,
    /// Espaço livre, na ordem das perguntas.
    livre: RefCell<Vec<u64>>,
    tamanho_hib: Option<u64>,
    falhar: bool,
    chamadas: RefCell<Vec<String>>,
    perguntou_livre: Cell<u32>,
    gancho: Option<GanchoDeTeste>,
}

impl Dub {
    fn novo(raiz: &Path) -> Self {
        Dub {
            elevado: true,
            bases: Bases {
                windows: raiz.join("Windows"),
                disco: raiz.to_path_buf(),
            },
            agora: SystemTime::now(),
            livre: RefCell::new(Vec::new()),
            tamanho_hib: None,
            falhar: false,
            chamadas: RefCell::new(Vec::new()),
            perguntou_livre: Cell::new(0),
            gancho: None,
        }
    }

    fn chamadas(&self) -> Vec<String> {
        self.chamadas.borrow().clone()
    }
}

impl Ambiente for Dub {
    fn gancho_apagar(&self) -> Option<&dyn Fn(&Path)> {
        self.gancho.as_deref()
    }
    fn elevado(&self) -> bool {
        self.elevado
    }
    fn bases(&self) -> Bases {
        self.bases.clone()
    }
    fn agora(&self) -> SystemTime {
        self.agora
    }
    fn espaco_livre(&self) -> Option<u64> {
        self.perguntou_livre.set(self.perguntou_livre.get() + 1);
        let mut v = self.livre.borrow_mut();
        if v.is_empty() {
            None
        } else {
            Some(v.remove(0))
        }
    }
    fn tamanho_da_hibernacao(&self) -> Option<u64> {
        self.tamanho_hib
    }
    fn limpar_componentes(&self) -> Result<(), Falha> {
        self.chamadas.borrow_mut().push("dism".into());
        if self.falhar {
            Err(Falha)
        } else {
            Ok(())
        }
    }
    fn hibernacao(&self, ligar: bool) -> Result<(), Falha> {
        self.chamadas
            .borrow_mut()
            .push(format!("hibernacao {}", if ligar { "on" } else { "off" }));
        if self.falhar {
            Err(Falha)
        } else {
            Ok(())
        }
    }
}

fn pasta() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

// ---------------------------------------------------------------------------
// Recusa do que está fora da lista
// ---------------------------------------------------------------------------

#[test]
fn so_os_quatro_codigos_da_lista_existem() {
    let codigos: Vec<_> = Acao::TODAS.iter().map(|a| a.codigo()).collect();
    assert_eq!(
        codigos,
        [
            "temporarios_windows",
            "componentes_windows",
            "hibernacao",
            "religar_hibernacao"
        ]
    );
    for c in &codigos {
        assert!(Acao::do_codigo(c).is_some());
    }
}

#[test]
fn pedido_fora_da_lista_e_recusado_sem_tocar_em_nada() {
    let t = pasta();
    let dub = Dub::novo(t.path());
    let pedidos: Vec<Vec<&str>> = vec![
        vec![],
        vec!["temporarios_windows"],
        vec!["--acao"],
        vec!["--acao", ""],
        vec!["--acao", "formatar"],
        vec!["--acao", "HIBERNACAO"],
        vec!["--acao", " hibernacao"],
        vec!["--acao", "hibernacao "],
        vec!["--ACAO", "hibernacao"],
        vec!["--acao", "hibernacao", "--forcar"],
        vec!["--acao", "temporarios_windows", "C:\\Users"],
        vec!["--acao", "C:\\Windows\\System32"],
        vec!["--acao", "..\\..\\Windows"],
        vec!["--acao", "temporarios_windows;calc"],
        vec!["--acao=hibernacao"],
        vec!["--caminho", "C:\\"],
        vec!["--acao", "hibernacao", "--acao", "componentes_windows"],
    ];
    for p in pedidos {
        assert_eq!(executar(&p, &dub), Saida::ForaDaLista, "pedido {p:?}");
    }
    assert!(dub.chamadas().is_empty());
    assert_eq!(dub.perguntou_livre.get(), 0);
}

#[test]
fn pedido_fora_da_lista_e_recusado_mesmo_sem_administrador() {
    let t = pasta();
    let mut dub = Dub::novo(t.path());
    dub.elevado = false;
    assert_eq!(executar(&["--acao", "formatar"], &dub), Saida::ForaDaLista);
}

#[test]
fn sem_administrador_nada_roda() {
    let t = pasta();
    let mut dub = Dub::novo(t.path());
    dub.elevado = false;
    for a in Acao::TODAS {
        assert_eq!(executar(&["--acao", a.codigo()], &dub), Saida::SemAdmin);
    }
    assert!(dub.chamadas().is_empty());
}

// ---------------------------------------------------------------------------
// Código de saída
// ---------------------------------------------------------------------------

#[test]
fn codigo_de_saida_vai_e_volta() {
    for s in [
        Saida::Feito,
        Saida::ForaDaLista,
        Saida::SemAdmin,
        Saida::Falhou,
        Saida::Liberou(1),
        Saida::Liberou(123_456),
    ] {
        assert_eq!(Saida::do_codigo(s.codigo()), s, "{s:?}");
    }
    assert_eq!(Saida::Liberou(1).bytes(), Some(1024));
    assert_eq!(Saida::Feito.bytes(), Some(0));
    for s in [Saida::ForaDaLista, Saida::SemAdmin, Saida::Falhou] {
        assert_eq!(s.bytes(), None);
    }
}

#[test]
fn queda_do_processo_ou_codigo_estranho_nunca_vale_como_espaco_liberado() {
    // 1 = erro genérico; 0xC0000005 = acesso inválido; 0xC000013A = Ctrl+C;
    // 1223 e 5 = erros do Windows.
    for c in [
        1,
        5,
        15,
        1223,
        0xC000_0005,
        0xC000_013A,
        u32::MAX,
        0x4000_0000,
    ] {
        assert_eq!(Saida::do_codigo(c), Saida::Falhou, "{c:#x}");
    }
}

#[test]
fn espaco_enorme_nao_estoura_o_codigo() {
    let s = Saida::liberou_bytes(u64::MAX);
    assert!(s.codigo() <= TETO);
    assert!(matches!(Saida::do_codigo(s.codigo()), Saida::Liberou(_)));
    // Menos de 1 KiB não aparece como espaço liberado.
    assert_eq!(Saida::liberou_bytes(1000), Saida::Feito);
}

// ---------------------------------------------------------------------------
// Temporários do Windows
// ---------------------------------------------------------------------------

fn escrever(p: &Path, tam: usize) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, vec![b'x'; tam]).unwrap();
}

#[test]
fn temporarios_apaga_o_antigo_e_mantem_o_recente() {
    let t = pasta();
    let temp = t.path().join("Windows").join("Temp");
    escrever(&temp.join("velho.tmp"), 4096);
    escrever(&temp.join("sub").join("velho2.tmp"), 8192);
    let mut dub = Dub::novo(t.path());
    // "Agora" daqui a 30 dias: tudo o que acabou de ser criado já tem 30 dias.
    dub.agora = SystemTime::now() + 30 * DIA;
    let s = executar(&["--acao", "temporarios_windows"], &dub);
    assert_eq!(s, Saida::Liberou(12));
    assert!(!temp.join("velho.tmp").exists());
    assert!(!temp.join("sub").join("velho2.tmp").exists());
    assert!(temp.is_dir(), "a pasta Temp em si fica");

    // Recente (1 dia): fica.
    escrever(&temp.join("novo.tmp"), 4096);
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + DIA;
    let s = executar(&["--acao", "temporarios_windows"], &dub);
    assert_eq!(s, Saida::Feito);
    assert!(temp.join("novo.tmp").exists());
}

#[test]
fn temporarios_nao_toca_fora_de_windows_temp() {
    let t = pasta();
    escrever(&t.path().join("Windows").join("Temp").join("a.tmp"), 10);
    escrever(&t.path().join("Windows").join("System32").join("x.dll"), 10);
    escrever(&t.path().join("Windows").join("Logs").join("l.log"), 10);
    escrever(&t.path().join("Users").join("eu").join("doc.txt"), 10);
    escrever(&t.path().join("Arquivo.txt"), 10);
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    executar(&["--acao", "temporarios_windows"], &dub);
    assert!(!t.path().join("Windows/Temp/a.tmp").exists());
    for f in [
        "Windows/System32/x.dll",
        "Windows/Logs/l.log",
        "Users/eu/doc.txt",
        "Arquivo.txt",
    ] {
        assert!(t.path().join(f).exists(), "{f} tinha de ficar");
    }
}

#[cfg(windows)]
fn criar_junction(link: &Path, alvo: &Path) -> bool {
    std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(alvo)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
#[test]
fn temporarios_nao_segue_atalho_de_pasta_dentro_de_temp() {
    let t = pasta();
    let fora = pasta();
    escrever(&fora.path().join("importante.doc"), 100);
    let temp = t.path().join("Windows").join("Temp");
    escrever(&temp.join("a.tmp"), 10);
    assert!(criar_junction(&temp.join("atalho"), fora.path()));
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    executar(&["--acao", "temporarios_windows"], &dub);
    assert!(fora.path().join("importante.doc").exists());
    assert!(!temp.join("a.tmp").exists());
}

#[cfg(windows)]
#[test]
fn temporarios_troca_de_pasta_por_juncao_durante_a_limpeza_nao_apaga_fora() {
    // A corrida do B8: entre listar e apagar, um usuário comum troca uma
    // subpasta de Temp por uma junção para fora. Nada de fora pode sumir.
    let t = pasta();
    let fora = pasta();
    for i in 0..20 {
        escrever(&fora.path().join(format!("importante{i}.doc")), 100);
    }
    let temp = t.path().join("Windows").join("Temp");
    escrever(&temp.join("a.tmp"), 10);
    for i in 0..20 {
        escrever(&temp.join("X").join(format!("f{i}.tmp")), 100);
    }
    let temp_g = temp.clone();
    let fora_g = fora.path().to_path_buf();
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    dub.gancho = Some(Box::new(move |dir| {
        if dir == temp_g {
            // Troca X por uma junção para a pasta de fora.
            fs::rename(temp_g.join("X"), temp_g.join("X_antiga")).unwrap();
            assert!(criar_junction(&temp_g.join("X"), &fora_g));
        }
    }));
    let s = executar(&["--acao", "temporarios_windows"], &dub);
    for i in 0..20 {
        assert!(
            fora.path().join(format!("importante{i}.doc")).exists(),
            "importante{i}.doc de fora foi apagado"
        );
    }
    // O que é de Temp e não foi trocado sai; o resultado não conta o de fora.
    assert!(!temp.join("a.tmp").exists());
    match s {
        Saida::Liberou(kib) => assert!(kib <= 1, "contou bytes demais: {kib} KiB"),
        Saida::Feito => {}
        outra => panic!("saída inesperada: {outra:?}"),
    }
}

#[cfg(windows)]
#[test]
fn temporarios_pasta_em_uso_pela_limpeza_nao_pode_ser_trocada() {
    // Enquanto a limpeza trabalha numa pasta, ela fica presa: renomear ou
    // trocar essa pasta (o que abriria a corrida) é recusado pelo Windows.
    let t = pasta();
    let temp = t.path().join("Windows").join("Temp");
    escrever(&temp.join("sub").join("velho.tmp"), 10);
    let resultado: std::rc::Rc<std::cell::RefCell<Vec<(String, bool)>>> = Default::default();
    let r = resultado.clone();
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    dub.gancho = Some(Box::new(move |dir| {
        let nome = dir.file_name().unwrap().to_string_lossy().to_string();
        let ok = fs::rename(dir, dir.with_file_name(format!("{nome}_trocada"))).is_ok();
        r.borrow_mut().push((nome, ok));
    }));
    executar(&["--acao", "temporarios_windows"], &dub);
    let v = resultado.borrow();
    assert!(
        v.iter().any(|(n, _)| n == "sub"),
        "o gancho não rodou em sub"
    );
    assert!(
        v.iter().all(|(_, trocou)| !trocou),
        "uma pasta em uso foi renomeada: {v:?}"
    );
}

#[cfg(windows)]
#[test]
fn temporarios_apaga_arquivo_somente_leitura_antigo_e_pasta_vazia_antiga() {
    let t = pasta();
    let temp = t.path().join("Windows").join("Temp");
    escrever(&temp.join("sub").join("leitura.tmp"), 100);
    let f = temp.join("sub").join("leitura.tmp");
    let mut perm = fs::metadata(&f).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(&f, perm).unwrap();
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    let s = executar(&["--acao", "temporarios_windows"], &dub);
    assert!(!f.exists(), "o somente leitura antigo devia sair");
    assert!(!temp.join("sub").exists(), "a pasta que ficou vazia sai");
    assert!(temp.is_dir());
    assert_eq!(s, Saida::Feito, "{s:?}");
}

#[cfg(windows)]
#[test]
fn temporarios_recusa_quando_a_propria_temp_e_um_atalho() {
    let t = pasta();
    let fora = pasta();
    escrever(&fora.path().join("importante.doc"), 100);
    fs::create_dir_all(t.path().join("Windows")).unwrap();
    assert!(criar_junction(
        &t.path().join("Windows").join("Temp"),
        fora.path()
    ));
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    let s = executar(&["--acao", "temporarios_windows"], &dub);
    assert_eq!(s, Saida::Falhou);
    assert!(fora.path().join("importante.doc").exists());
}

#[cfg(windows)]
#[test]
fn temporarios_recusa_quando_a_pasta_windows_e_um_atalho() {
    let t = pasta();
    let fora = pasta();
    escrever(&fora.path().join("Temp").join("importante.doc"), 100);
    assert!(criar_junction(&t.path().join("Windows"), fora.path()));
    let mut dub = Dub::novo(t.path());
    dub.agora = SystemTime::now() + 30 * DIA;
    executar(&["--acao", "temporarios_windows"], &dub);
    assert!(fora.path().join("Temp").join("importante.doc").exists());
}

#[test]
fn temporarios_sem_a_pasta_nao_e_erro() {
    let t = pasta();
    let dub = Dub::novo(t.path());
    assert_eq!(
        executar(&["--acao", "temporarios_windows"], &dub),
        Saida::Feito
    );
}

// ---------------------------------------------------------------------------
// Componentes antigos do Windows e hibernação
// ---------------------------------------------------------------------------

#[test]
fn componentes_so_chama_a_ferramenta_oficial_e_conta_o_espaco_livre() {
    let t = pasta();
    let dub = Dub::novo(t.path());
    *dub.livre.borrow_mut() = vec![10 * 1024 * 1024, 15 * 1024 * 1024];
    let s = executar(&["--acao", "componentes_windows"], &dub);
    assert_eq!(s, Saida::Liberou(5 * 1024));
    assert_eq!(dub.chamadas(), ["dism"]);
}

#[test]
fn componentes_que_falha_nao_diz_que_liberou() {
    let t = pasta();
    let mut dub = Dub::novo(t.path());
    dub.falhar = true;
    *dub.livre.borrow_mut() = vec![1, 2];
    assert_eq!(
        executar(&["--acao", "componentes_windows"], &dub),
        Saida::Falhou
    );
}

#[test]
fn componentes_sem_leitura_de_espaco_conclui_sem_numero() {
    let t = pasta();
    let dub = Dub::novo(t.path());
    assert_eq!(
        executar(&["--acao", "componentes_windows"], &dub),
        Saida::Feito
    );
}

#[test]
fn hibernacao_desliga_e_conta_o_tamanho_do_arquivo() {
    let t = pasta();
    let mut dub = Dub::novo(t.path());
    dub.tamanho_hib = Some(3 * 1024 * 1024 * 1024);
    let s = executar(&["--acao", "hibernacao"], &dub);
    assert_eq!(s.bytes(), Some(3 * 1024 * 1024 * 1024));
    assert_eq!(dub.chamadas(), ["hibernacao off"]);
}

#[test]
fn hibernacao_que_falha_nao_diz_que_liberou() {
    let t = pasta();
    let mut dub = Dub::novo(t.path());
    dub.tamanho_hib = Some(1 << 30);
    dub.falhar = true;
    assert_eq!(executar(&["--acao", "hibernacao"], &dub), Saida::Falhou);
}

#[test]
fn religar_a_hibernacao_liga_e_nao_conta_espaco() {
    let t = pasta();
    let mut dub = Dub::novo(t.path());
    dub.tamanho_hib = Some(1 << 30);
    let s = executar(&["--acao", "religar_hibernacao"], &dub);
    assert_eq!(s, Saida::Feito);
    assert_eq!(dub.chamadas(), ["hibernacao on"]);
}

// ---------------------------------------------------------------------------
// O lado do app: lançador (UAC) de mentira
// ---------------------------------------------------------------------------

struct LancadorDub {
    resposta: Mutex<Result<u32, Lancamento>>,
    chamadas: Mutex<Vec<String>>,
}

impl LancadorDub {
    fn novo(resposta: Result<u32, Lancamento>) -> Arc<Self> {
        Arc::new(Self {
            resposta: Mutex::new(resposta),
            chamadas: Mutex::new(Vec::new()),
        })
    }
    fn chamadas(&self) -> Vec<String> {
        self.chamadas.lock().unwrap().clone()
    }
}

impl Lancador for LancadorDub {
    fn rodar_elevado(&self, _programa: &Path, acao: &str) -> Result<u32, Lancamento> {
        self.chamadas.lock().unwrap().push(acao.to_string());
        *self.resposta.lock().unwrap()
    }
}

/// `<raiz>/Program Files/Organizador/organizador.exe` e o ajudante ao lado.
struct Instalacao {
    _t: tempfile::TempDir,
    exe: PathBuf,
    program_files: PathBuf,
}

fn instalacao(com_ajudante: bool, dentro_de_program_files: bool) -> Instalacao {
    let t = pasta();
    let program_files = t.path().join("Program Files");
    let pasta_app = if dentro_de_program_files {
        program_files.join("Organizador")
    } else {
        t.path().join("Downloads").join("Organizador")
    };
    fs::create_dir_all(&pasta_app).unwrap();
    fs::create_dir_all(&program_files).unwrap();
    let exe = pasta_app.join("organizador.exe");
    fs::write(&exe, b"app").unwrap();
    if com_ajudante {
        fs::write(pasta_app.join(NOME_DO_PROGRAMA), b"ajudante").unwrap();
    }
    Instalacao {
        _t: t,
        exe,
        program_files,
    }
}

fn admin(i: &Instalacao, l: Arc<LancadorDub>) -> AdminDoAjudante {
    AdminDoAjudante::novo(&i.exe, vec![i.program_files.clone()], l)
}

#[test]
fn instalado_em_program_files_esta_disponivel_e_devolve_os_bytes() {
    let i = instalacao(true, true);
    let l = LancadorDub::novo(Ok(Saida::Liberou(2).codigo()));
    let a = admin(&i, l.clone());
    assert!(a.disponivel());
    assert_eq!(a.executar("hibernacao").unwrap(), 2048);
    assert_eq!(l.chamadas(), ["hibernacao"]);
}

#[test]
fn fora_de_program_files_nao_esta_disponivel_e_nunca_abre_o_ajudante() {
    let i = instalacao(true, false);
    let l = LancadorDub::novo(Ok(0));
    let a = admin(&i, l.clone());
    assert!(!a.disponivel());
    assert!(a.executar("temporarios_windows").is_err());
    assert!(l.chamadas().is_empty());
}

#[test]
fn sem_o_arquivo_do_ajudante_nao_esta_disponivel() {
    let i = instalacao(false, true);
    let l = LancadorDub::novo(Ok(0));
    let a = admin(&i, l.clone());
    assert!(!a.disponivel());
    assert!(a.executar("hibernacao").is_err());
    assert!(l.chamadas().is_empty());
}

#[test]
fn ajudante_que_e_pasta_nao_vale() {
    let i = instalacao(false, true);
    fs::create_dir_all(i.exe.parent().unwrap().join(NOME_DO_PROGRAMA)).unwrap();
    let a = admin(&i, LancadorDub::novo(Ok(0)));
    assert!(!a.disponivel());
}

#[test]
fn o_app_so_pede_codigos_da_lista_e_nunca_caminho() {
    let i = instalacao(true, true);
    let l = LancadorDub::novo(Ok(0));
    let a = admin(&i, l.clone());
    for c in [
        "",
        "formatar",
        "C:\\Windows\\Temp",
        "temporarios_windows --pasta C:\\",
        "HIBERNACAO",
        "../x",
    ] {
        assert!(a.executar(c).is_err(), "{c:?}");
    }
    assert!(l.chamadas().is_empty());
    // Os quatro da lista passam, e só o código vai na linha de comando.
    for ac in Acao::TODAS {
        assert!(a.executar(ac.codigo()).is_ok());
    }
    assert_eq!(l.chamadas().len(), 4);
}

#[test]
fn permissao_negada_vira_negado_e_o_app_segue() {
    let i = instalacao(true, true);
    let l = LancadorDub::novo(Err(Lancamento::Negado));
    let a = admin(&i, l.clone());
    // O ajudante continua "disponível": negar uma vez não desliga o app nem
    // impede de tentar de novo depois.
    assert!(a.disponivel());
    assert!(a.executar("componentes_windows").is_err());
    assert!(a.disponivel());
    *l.resposta.lock().unwrap() = Ok(Saida::Liberou(1).codigo());
    assert_eq!(a.executar("componentes_windows").unwrap(), 1024);
}

#[test]
fn distingue_o_que_nao_comecou_do_que_nao_da_para_confirmar() {
    let i = instalacao(true, true);
    for (r, esperado) in [
        (Err(Lancamento::Negado), FalhaAdmin::Negado),
        (Err(Lancamento::Falhou), FalhaAdmin::Negado),
        (Ok(Saida::ForaDaLista.codigo()), FalhaAdmin::Negado),
        (Ok(Saida::SemAdmin.codigo()), FalhaAdmin::Negado),
        (Err(Lancamento::SemResposta), FalhaAdmin::Incerto),
        (Ok(Saida::Falhou.codigo()), FalhaAdmin::Incerto),
        (Ok(0xC000_0005), FalhaAdmin::Incerto),
        (Ok(1), FalhaAdmin::Incerto),
    ] {
        let a = admin(&i, LancadorDub::novo(r));
        assert_eq!(a.executar("temporarios_windows"), Err(esperado), "{r:?}");
    }
}

// ---------------------------------------------------------------------------
// Testes de verdade: só na CI (máquina descartável, já com administrador)
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod reais {
    use super::*;
    use crate::ajudante::windows::AmbienteReal;
    use std::fs::FileTimes;
    use std::os::windows::fs::FileTimesExt;

    /// Só a CI: nunca no computador de quem desenvolve.
    fn so_na_ci() -> bool {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("fora da CI: pulado (mexeria no Windows de verdade)");
            return false;
        }
        true
    }

    fn envelhecer(p: &Path, dias: u64) {
        let t = SystemTime::now() - DIA * (dias as u32);
        let f = fs::OpenOptions::new().write(true).open(p).unwrap();
        f.set_times(FileTimes::new().set_modified(t).set_created(t))
            .unwrap();
    }

    /// Passo do teste de instalação da CI: o app instalado (pasta dada em
    /// `ORGANIZADOR_EXE_INSTALADO`) confia no ajudante que está ao lado, em
    /// Program Files. Uma cópia dos dois fora de Program Files é recusada.
    #[test]
    #[ignore = "usa o app instalado pelo instalador e só roda na CI"]
    fn real_instalacao_ajudante_e_aceito_so_em_program_files() {
        if !so_na_ci() {
            return;
        }
        let exe = PathBuf::from(
            std::env::var_os("ORGANIZADOR_EXE_INSTALADO").expect("ORGANIZADOR_EXE_INSTALADO"),
        );
        let raizes = crate::analise::raizes::Raizes::reais().expect("raizes reais");
        let lanc = LancadorDub::novo(Ok(0));
        let admin = AdminDoAjudante::novo(&exe, raizes.program_files.clone(), lanc.clone());
        assert!(admin.disponivel(), "o ajudante instalado devia ser aceito");
        assert!(lanc.chamadas().is_empty(), "nada devia ter sido aberto");

        // Controle negativo: os mesmos dois programas numa pasta qualquer.
        let t = pasta();
        let pasta_exe = exe.parent().unwrap();
        let copia = t.path().join("organizador.exe");
        fs::copy(&exe, &copia).unwrap();
        fs::copy(
            pasta_exe.join(NOME_DO_PROGRAMA),
            t.path().join(NOME_DO_PROGRAMA),
        )
        .unwrap();
        let fora = AdminDoAjudante::novo(&copia, raizes.program_files.clone(), lanc);
        assert!(
            !fora.disponivel(),
            "fora de Program Files não pode ser aceito"
        );
    }

    /// Passo do teste de instalação da CI: liga o aviso pelo mesmo caminho do
    /// app (agendador de verdade apontando para o app instalado).
    #[test]
    #[ignore = "cria a tarefa do aviso de verdade e só roda na CI"]
    fn real_instalacao_liga_o_aviso() {
        use crate::aviso::windows::AgendadorWindows;
        use crate::aviso::{pasta_do_aviso, Armazem, Servico};
        use crate::contrato::{ConfigAvisoSemanal, DiaSemana};
        if !so_na_ci() {
            return;
        }
        let exe = PathBuf::from(
            std::env::var_os("ORGANIZADOR_EXE_INSTALADO").expect("ORGANIZADOR_EXE_INSTALADO"),
        );
        let raizes = crate::analise::raizes::Raizes::reais().expect("raizes reais");
        let ag = Arc::new(AgendadorWindows::novo(exe));
        let servico = Servico::novo(Armazem::novo(pasta_do_aviso(&raizes)), ag.clone());
        let config = ConfigAvisoSemanal {
            ligado: true,
            dia: DiaSemana::Sexta,
            hora: 18,
            minuto: 5,
        };
        let estado = servico.aplicar(config).expect("ligar o aviso");
        assert!(estado.agendamento_ativo);
        assert!(
            crate::aviso::Agendador::existe(&*ag),
            "a tarefa devia existir"
        );
    }

    #[test]
    #[ignore = "mexe no Windows de verdade e só roda na CI"]
    fn real_ajudante_temporarios_apaga_so_o_antigo_de_windows_temp() {
        if !so_na_ci() {
            return;
        }
        let amb = AmbienteReal;
        assert!(amb.elevado(), "a máquina da CI deveria ter administrador");
        let temp = amb.bases().windows.join("Temp");
        let dir = temp.join(format!("organizador-teste-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let velho = dir.join("velho.tmp");
        let novo = dir.join("novo.tmp");
        fs::write(&velho, vec![b'x'; 300_000]).unwrap();
        fs::write(&novo, b"novo").unwrap();
        envelhecer(&velho, 10);
        // Um arquivo fora de Windows\Temp nunca é tocado.
        let fora = tempfile::tempdir().unwrap();
        fs::write(fora.path().join("fora.tmp"), b"fora").unwrap();
        envelhecer(&fora.path().join("fora.tmp"), 10);

        let s = executar(&["--acao", "temporarios_windows"], &amb);
        assert!(s.bytes().is_some(), "{s:?}");
        assert!(
            !velho.exists(),
            "o arquivo de 10 dias devia ter sido apagado"
        );
        assert!(novo.exists(), "o arquivo recente devia ficar");
        assert!(fora.path().join("fora.tmp").exists());
        assert!(temp.is_dir());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "mexe no Windows de verdade e só roda na CI"]
    fn real_ajudante_componentes_dism_conclui() {
        if !so_na_ci() {
            return;
        }
        let amb = AmbienteReal;
        assert!(amb.elevado());
        let s = executar(&["--acao", "componentes_windows"], &amb);
        eprintln!("DISM StartComponentCleanup na CI: {s:?}");
        assert!(
            matches!(s, Saida::Feito | Saida::Liberou(_)),
            "DISM falhou na CI: {s:?}"
        );
    }

    #[test]
    #[ignore = "mexe no Windows de verdade e só roda na CI"]
    fn real_ajudante_hibernacao_desliga_e_religa() {
        if !so_na_ci() {
            return;
        }
        let amb = AmbienteReal;
        assert!(amb.elevado());
        let arquivo = amb.bases().disco.join("hiberfil.sys");
        let antes = arquivo.exists();
        let s = executar(&["--acao", "hibernacao"], &amb);
        eprintln!("hibernação: existia={antes}, desligar={s:?}");
        if s == Saida::Falhou {
            // A máquina virtual da CI pode não ter hibernação: nesse caso o
            // teste real não prova nada e a lógica fica coberta pelo dublê.
            eprintln!("SEM SUPORTE NA CI: powercfg /hibernate off falhou");
            return;
        }
        assert!(!arquivo.exists(), "o arquivo de hibernação devia sumir");
        let r = executar(&["--acao", "religar_hibernacao"], &amb);
        if r == Saida::Falhou && !antes {
            // Visto na CI: a máquina virtual não tem hibernação e o Windows
            // recusa ligar. Só nesse caso (não existia antes) o teste aceita.
            eprintln!(
                "SEM SUPORTE NA CI: powercfg /hibernate on falhou; religar fica coberto pelo dublê"
            );
            return;
        }
        assert_eq!(r, Saida::Feito);
        // Deixa a máquina como estava.
        if !antes {
            let _ = executar(&["--acao", "hibernacao"], &amb);
        }
    }
}
