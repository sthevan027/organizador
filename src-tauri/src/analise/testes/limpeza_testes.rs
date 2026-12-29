//! Testes do motor de limpeza (Tarefa 5). Só nomes inventados, só pastas
//! temporárias criadas aqui e uma Lixeira de mentira. Nada toca o PC de quem
//! roda os testes.

use super::*;
use crate::analise::historico::Armazenamento;
use crate::analise::limpeza::{
    Acum, Admin, AdminIndisponivel, Apagador, FalhaAdmin, Limites, GANCHO,
};
use crate::analise::lixeira::LixeiraDeTeste;
use crate::contrato::{
    total_selecionado, Confirmacao, ItemApagado, PedidoHistorico, PedidoLimpeza, PedidoPrevia,
    ProgressoLimpeza, ResultadoLimpeza,
};

// ---------------------------------------------------------------------------
// Apoio
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ColetorL {
    eventos: Mutex<Vec<ProgressoLimpeza>>,
}

impl Emissor for ColetorL {
    fn emitir(&self, _p: &ProgressoAnalise) {}

    fn emitir_limpeza(&self, p: &ProgressoLimpeza) {
        self.eventos.lock().unwrap().push(p.clone());
    }
}

impl ColetorL {
    fn esperar_final(&self) -> Vec<ProgressoLimpeza> {
        let limite = Instant::now() + Duration::from_secs(60);
        loop {
            let v = self.eventos.lock().unwrap().clone();
            if v.last().is_some_and(|p| p.estado.eh_final()) {
                return v;
            }
            assert!(Instant::now() < limite, "o evento final não chegou");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Ajudante com administrador de mentira.
struct AdminDeTeste {
    disponivel: bool,
    resposta: Result<u64, FalhaAdmin>,
    chamadas: Mutex<Vec<String>>,
}

impl Admin for AdminDeTeste {
    fn disponivel(&self) -> bool {
        self.disponivel
    }

    fn executar(&self, codigo: &str) -> Result<u64, FalhaAdmin> {
        self.chamadas.lock().unwrap().push(codigo.to_string());
        self.resposta
    }
}

struct Amb {
    arv: Arvore,
    hist: tempfile::TempDir,
    motor: Motor,
    sistema: Arc<Falso>,
    lixeira: Arc<LixeiraDeTeste>,
    historico: Arc<Armazenamento>,
}

impl Amb {
    fn novo(arv: Arvore, sistema: Arc<Falso>) -> Self {
        Self::completo(arv, sistema, Arc::new(AdminIndisponivel), relogio_futuro)
    }

    fn completo(
        arv: Arvore,
        sistema: Arc<Falso>,
        admin: Arc<dyn Admin>,
        relogio: fn() -> SystemTime,
    ) -> Self {
        let hist = tempfile::tempdir().unwrap();
        let lixeira = Arc::new(LixeiraDeTeste::novo(arv.raiz()));
        let historico = Arc::new(Armazenamento::novo(hist.path().join("app")));
        let motor = Motor::novo_com_dubles(
            arv.raizes(),
            sistema.clone(),
            relogio,
            lixeira.clone(),
            admin,
            historico.clone(),
        );
        Self {
            arv,
            hist,
            motor,
            sistema,
            lixeira,
            historico,
        }
    }

    fn analisar(&self) -> Analise {
        let c = Arc::new(Coletor::default());
        let id = self.motor.iniciar_analise(c.clone()).unwrap().analise_id;
        let a = esperar(&self.motor, &id).unwrap();
        c.esperar_final();
        a
    }

    /// Pedido com uma prévia registrada para exatamente estes itens.
    fn confirmado(&self, a: &Analise, codigos: &[&str]) -> PedidoLimpeza {
        let mut p = pedido(a, codigos);
        self.motor.previa_de_teste(&mut p);
        p
    }

    fn comecar(
        &self,
        a: &Analise,
        codigos: &[&str],
    ) -> (Result<IdOperacao, ErroContrato>, Arc<ColetorL>) {
        let p = self.confirmado(a, codigos);
        let c = Arc::new(ColetorL::default());
        let r = self.motor.limpar(&p, c.clone()).map(|r| r.limpeza_id);
        (r, c)
    }

    /// Limpa e espera o fim. A limpeza precisa ser aceita.
    fn limpar(&self, a: &Analise, codigos: &[&str]) -> ResultadoLimpeza {
        let (r, c) = self.comecar(a, codigos);
        let id = r.expect("a limpeza devia ser aceita");
        let eventos = c.esperar_final();
        assert_eq!(eventos.last().unwrap().operacao_id, id);
        let res = self.motor.resultado_limpeza(&id).unwrap();
        assert!(res.invariantes_ok(), "{res:?}");
        assert_eq!(res.estado, eventos.last().unwrap().estado);
        res
    }

    /// O pedido precisa ser recusado; devolve o código do erro.
    fn recusada(&self, a: &Analise, codigos: &[&str]) -> CodigoErro {
        match self.comecar(a, codigos).0 {
            Ok(_) => panic!("a limpeza devia ser recusada"),
            Err(e) => e.codigo,
        }
    }

    fn total_historico(&self) -> u64 {
        self.motor
            .historico(&PedidoHistorico {
                pagina: 1,
                por_pagina: None,
            })
            .map_or(0, |p| p.total)
    }
}

fn pedido(a: &Analise, codigos: &[&str]) -> PedidoLimpeza {
    let cs: Vec<CodigoItem> = codigos
        .iter()
        .map(|c| CodigoItem((*c).to_string()))
        .collect();
    PedidoLimpeza {
        analise_id: a.analise_id.clone(),
        previa_id: Default::default(),
        confirmacao: Confirmacao {
            confirmado: true,
            bytes_exibidos: total_selecionado(a, &cs),
        },
        codigos: cs,
    }
}

/// Código do sub-item de `item` cujo nome contém `texto`.
fn sub(a: &Analise, item: &str, texto: &str) -> String {
    let i = achar(&a.itens, item).unwrap_or_else(|| panic!("item {item} não listado"));
    let s = i
        .sub_itens
        .iter()
        .find(|s| s.nome.contains(texto))
        .unwrap_or_else(|| panic!("sub-item {texto} não listado"));
    s.codigo.0.clone()
}

fn apagado<'a>(r: &'a ResultadoLimpeza, c: &str) -> Option<&'a ItemApagado> {
    r.apagados.iter().find(|a| a.codigo.0 == c)
}

fn pulado(r: &ResultadoLimpeza, c: &str, m: MotivoPulo) -> bool {
    r.pulados.iter().any(|p| p.codigo.0 == c && p.motivo == m)
}

fn existe(p: &Path) -> bool {
    fs::symlink_metadata(caminho_longo(p)).is_ok()
}

/// Impressão digital de um arquivo ou de uma pasta.
fn foto(p: &Path) -> u64 {
    if fs::symlink_metadata(caminho_longo(p)).unwrap().is_dir() {
        hash_arvore(p)
    } else {
        let mut h = DefaultHasher::new();
        fs::read(caminho_longo(p)).unwrap().hash(&mut h);
        h.finish()
    }
}

fn amb_completo() -> Amb {
    Amb::novo(arvore_completa(), Falso::com_programas(programas_falsos()))
}

fn na_lixeira(arv: &Arvore) -> Vec<String> {
    let dono = arv.caminho("$Recycle.Bin/S-1-5-21-0-0-0-1000");
    match fs::read_dir(dono) {
        Ok(l) => l
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// Caso 1 e 2: arquivo em uso e arquivo recente
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[test]
fn caso1_arquivo_em_uso_e_pulado_e_o_resto_sai() {
    use std::os::windows::fs::OpenOptionsExt;
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv.arquivo("usuario/AppData/Local/Temp/livre.tmp", 100);
    let preso = amb.arv.arquivo("usuario/AppData/Local/Temp/preso.tmp", 250);
    let a = amb.analisar();
    let _segura = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&preso)
        .unwrap();

    let r = amb.limpar(&a, &["temporarios_usuario"]);
    assert!(existe(&preso), "o arquivo em uso foi apagado");
    assert!(!existe(
        &amb.arv.caminho("usuario/AppData/Local/Temp/livre.tmp")
    ));
    assert_eq!(r.bytes_liberados, 100);
    assert_eq!(r.bytes_nao_apagados, 250);
    assert!(pulado(&r, "temporarios_usuario", MotivoPulo::EmUso));
    assert_eq!(r.estado, EstadoOperacao::Concluida);
}

#[test]
fn caso2_arquivo_recente_nao_e_listado_nem_apagado() {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv.arquivo("usuario/AppData/Local/Temp/velho.tmp", 100);
    let novo = amb
        .arv
        .arquivo("usuario/AppData/Local/Temp/recente.tmp", 70);
    let agora = futuro();
    let f = fs::OpenOptions::new().write(true).open(&novo).unwrap();
    f.set_modified(agora - Duration::from_secs(3_600)).unwrap();
    drop(f);
    let a = amb.analisar();
    let item = achar(&a.itens, "temporarios_usuario").unwrap();
    assert_eq!(item.tamanho_bytes, 100, "o recente entrou na conta");

    let r = amb.limpar(&a, &["temporarios_usuario"]);
    assert!(existe(&novo), "o arquivo recente foi apagado");
    assert!(!existe(
        &amb.arv.caminho("usuario/AppData/Local/Temp/velho.tmp")
    ));
    assert_eq!(r.bytes_liberados, 100);
    assert_eq!(r.bytes_nao_apagados, 0);
}

// ---------------------------------------------------------------------------
// Casos 3, 4 e E10: atalhos nunca são seguidos
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[test]
fn caso3_junction_para_fora_nao_e_entrada_na_limpeza() {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    let sentinela = Arvore::nova();
    sentinela.arquivo("segredo/importante.bin", 12_345);
    amb.arv
        .arquivo("usuario/AppData/Local/Temp/normal.tmp", 100);
    let link = amb.arv.caminho("usuario/AppData/Local/Temp/atalho");
    if !criar_junction(&link, sentinela.raiz()) {
        eprintln!("sem como criar junction aqui; teste pulado");
        return;
    }
    let antes = hash_arvore(sentinela.raiz());
    let a = amb.analisar();
    let r = amb.limpar(&a, &["temporarios_usuario"]);
    assert_eq!(hash_arvore(sentinela.raiz()), antes);
    assert_eq!(r.bytes_liberados, 100);
    assert!(!existe(
        &amb.arv.caminho("usuario/AppData/Local/Temp/normal.tmp")
    ));
    assert_eq!(
        r.bytes_anunciados, 100,
        "o anunciado inclui o que está atrás do atalho"
    );
}

/// Move uma pasta-base para `destino` e deixa uma junction no lugar.
#[cfg(windows)]
fn mover_base(amb: &Amb, fora: &Arvore, base: &str, destino: &str) -> bool {
    let de = amb.arv.caminho(base);
    let para = fora.caminho(destino);
    fs::create_dir_all(para.parent().unwrap()).unwrap();
    fs::rename(&de, &para).unwrap();
    criar_junction(&de, &para)
}

#[cfg(windows)]
fn amb_com_bases() -> Amb {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv
        .arquivo("usuario/AppData/Local/npm-cache/p.tgz", 500);
    amb.arv.arquivo("usuario/Downloads/dl_unico.bin", 900);
    amb
}

/// Cada caso: pasta movida e se o app continua seguindo a junction dela.
#[cfg(windows)]
const BASES_MOVIDAS: [(&str, &str, bool); 5] = [
    ("usuario", "disco2/usuario", true),
    ("usuario/AppData/Local", "disco2/local", true),
    ("usuario", "disco2/outra", false),
    ("usuario/AppData/Local", "disco2/outra", false),
    ("usuario/AppData", "disco2/outra", false),
];

#[cfg(windows)]
#[test]
fn caso4_pastas_base_movidas_na_analise() {
    for (base, destino, segue) in BASES_MOVIDAS {
        let amb = amb_com_bases();
        let fora = Arvore::nova();
        if !mover_base(&amb, &fora, base, destino) {
            eprintln!("sem como criar junction aqui; teste pulado");
            return;
        }
        let a = amb.analisar();
        let cache = achar(&a.itens, "cache_npm").is_some_and(|i| i.tamanho_bytes == 500);
        assert_eq!(cache, segue, "{base} -> {destino}");
        let download = na_lista(&a, "downloads_antigos", "dl_unico");
        assert_eq!(download, segue || base != "usuario", "{base} -> {destino}");
    }
}

#[cfg(windows)]
#[test]
fn caso4_pastas_base_movidas_depois_da_analise() {
    for (base, destino, segue) in BASES_MOVIDAS {
        let amb = amb_com_bases();
        let fora = Arvore::nova();
        let a = amb.analisar();
        if !mover_base(&amb, &fora, base, destino) {
            eprintln!("sem como criar junction aqui; teste pulado");
            return;
        }
        let antes = hash_arvore(fora.raiz());
        let r = amb.limpar(&a, &["cache_npm"]);
        if segue {
            assert_eq!(r.bytes_liberados, 500, "{base} -> {destino}");
        } else {
            assert!(
                pulado(&r, "cache_npm", MotivoPulo::AtalhoParaFora),
                "{base} -> {destino}: {r:?}"
            );
            assert_eq!(hash_arvore(fora.raiz()), antes);
        }
    }
}

#[cfg(windows)]
#[test]
fn caso4_pasta_trocada_por_junction_depois_da_analise() {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    let sentinela = Arvore::nova();
    sentinela.arquivo("p/importante.bin", 4_321);
    let raiz = amb.arv.pasta("usuario/AppData/Local/npm-cache");
    amb.arv
        .arquivo("usuario/AppData/Local/npm-cache/p.tgz", 500);
    amb.arv.arquivo("usuario/Downloads/dl_unico.bin", 900);
    amb.arv.arquivo("usuario/Downloads/pasta_x/dado.bin", 800);
    let a = amb.analisar();
    let pasta_x = sub(&a, "downloads_antigos", "pasta_x");

    // Troca a pasta do cache e a pasta do Downloads por atalhos para fora.
    let guardada = amb.arv.caminho("usuario/AppData/Local/npm-cache-orig");
    fs::rename(&raiz, &guardada).unwrap();
    if !criar_junction(&raiz, sentinela.raiz()) {
        eprintln!("sem como criar junction aqui; teste pulado");
        return;
    }
    let dl = amb.arv.caminho("usuario/Downloads/pasta_x");
    let dl_guardada = amb.arv.caminho("usuario/Downloads/pasta_x_orig");
    fs::rename(&dl, &dl_guardada).unwrap();
    assert!(criar_junction(&dl, sentinela.raiz()));
    let antes = hash_arvore(sentinela.raiz());
    let antes_guardada = hash_arvore(&guardada);

    let r = amb.limpar(&a, &["cache_npm", &pasta_x]);
    assert_eq!(hash_arvore(sentinela.raiz()), antes, "o atalho foi seguido");
    assert_eq!(hash_arvore(&guardada), antes_guardada);
    assert!(pulado(&r, "cache_npm", MotivoPulo::AtalhoParaFora));
    assert!(pulado(&r, &pasta_x, MotivoPulo::AtalhoParaFora));
    assert_eq!(r.bytes_liberados, 0);
    assert_eq!(r.bytes_enviados_lixeira, 0);
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
}

#[cfg(windows)]
#[test]
fn e10_pasta_de_compilacao_dentro_de_pasta_com_atalho_nao_e_seguida() {
    if !git_disponivel() {
        eprintln!("git não encontrado; teste pulado");
        return;
    }
    let amb = Amb::novo(
        Arvore::nova(),
        Falso::com_git(Git::Lista(vec!["target".into()])),
    );
    amb.arv
        .arquivo("usuario/Documents/grupo/proj/Cargo.toml", 30);
    amb.arv
        .arquivo("usuario/Documents/grupo/proj/target/x.bin", 60_000);
    let a = amb.analisar();
    let codigo = sub(&a, "pastas_compilacao", "proj");

    let grupo = amb.arv.caminho("usuario/Documents/grupo");
    let guardada = amb.arv.caminho("usuario/Documents/grupo_orig");
    fs::rename(&grupo, &guardada).unwrap();
    if !criar_junction(&grupo, &guardada) {
        eprintln!("sem como criar junction aqui; teste pulado");
        return;
    }
    let antes = hash_arvore(&guardada);
    let r = amb.limpar(&a, &[&codigo]);
    assert_eq!(
        hash_arvore(&guardada),
        antes,
        "a pasta de compilação foi apagada"
    );
    assert!(pulado(&r, &codigo, MotivoPulo::AtalhoParaFora));
    assert_eq!(r.bytes_liberados, 0);
}

// ---------------------------------------------------------------------------
// Caso 5: acentos e caminho com mais de 260 caracteres
// ---------------------------------------------------------------------------

#[test]
fn caso5_acentos_e_caminho_longo_somam_certo() {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    let mut rel = String::from("usuario/AppData/Local/Temp");
    for i in 0..6 {
        rel.push_str(&format!("/pasta_ação_çãé_{i}_{}", "x".repeat(40)));
    }
    rel.push_str("/arquivo_ç.tmp");
    let longo = amb.arv.arquivo(&rel, 777);
    assert!(longo.to_string_lossy().chars().count() > 260);
    amb.arv.arquivo("usuario/AppData/Local/Temp/ação.tmp", 23);
    let a = amb.analisar();
    assert_eq!(
        achar(&a.itens, "temporarios_usuario")
            .unwrap()
            .tamanho_bytes,
        800
    );

    let r = amb.limpar(&a, &["temporarios_usuario"]);
    assert_eq!(r.bytes_liberados, 800);
    assert_eq!(r.bytes_anunciados, 800);
    assert!(!existe(&longo));
    assert!(!existe(
        &amb.arv.caminho("usuario/AppData/Local/Temp/ação.tmp")
    ));
    assert!(r.pulados.is_empty() && r.erros.is_empty(), "{r:?}");
}

// ---------------------------------------------------------------------------
// Caso 6: sem permissão
// ---------------------------------------------------------------------------

/// Nega apagar (`DELETE` no arquivo e `DELETE_CHILD` na pasta) a todos.
#[cfg(windows)]
struct NegarApagar(Vec<PathBuf>);

#[cfg(windows)]
impl NegarApagar {
    fn novo(pasta: &Path, arquivo: &Path) -> Option<Self> {
        let rodar_icacls = |p: &Path, regra: &str| -> bool {
            Command::new("icacls")
                .arg(p)
                .args(["/deny", regra])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        };
        let guarda = Self(vec![pasta.to_path_buf(), arquivo.to_path_buf()]);
        if rodar_icacls(arquivo, "*S-1-1-0:(D)") && rodar_icacls(pasta, "*S-1-1-0:(DC)") {
            Some(guarda)
        } else {
            None
        }
    }
}

#[cfg(windows)]
impl Drop for NegarApagar {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = Command::new("icacls")
                .arg(p)
                .args(["/remove:d", "*S-1-1-0"])
                .output();
        }
    }
}

#[cfg(windows)]
#[test]
fn caso6_sem_permissao_e_pulado_e_nao_entra_na_conta() {
    // Prova de que a negação funciona neste PC, numa pasta à parte.
    let prova = Arvore::nova();
    let p_pasta = prova.pasta("p");
    let p_arq = prova.arquivo("p/x.tmp", 5);
    let Some(_g_prova) = NegarApagar::novo(&p_pasta, &p_arq) else {
        eprintln!("sem como negar aqui; teste pulado");
        return;
    };
    if fs::remove_file(&p_arq).is_ok() {
        eprintln!("a negação não vale neste PC; teste pulado");
        return;
    }

    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv.arquivo("usuario/AppData/Local/Temp/livre.tmp", 100);
    let fechada = amb.arv.pasta("usuario/AppData/Local/Temp/fechada");
    let trancado = amb
        .arv
        .arquivo("usuario/AppData/Local/Temp/fechada/preso.tmp", 200);
    let a = amb.analisar();
    let Some(_g) = NegarApagar::novo(&fechada, &trancado) else {
        eprintln!("sem como negar aqui; teste pulado");
        return;
    };
    let r = amb.limpar(&a, &["temporarios_usuario"]);
    assert!(existe(&trancado));
    assert!(pulado(&r, "temporarios_usuario", MotivoPulo::SemPermissao));
    assert_eq!(r.bytes_liberados, 100, "o negado entrou na conta");
    assert_eq!(r.bytes_nao_apagados, 200);
}

// ---------------------------------------------------------------------------
// Caso 7: administrador e Lixeira recusando
// ---------------------------------------------------------------------------

#[test]
fn caso7_item_de_admin_sem_ajudante_e_recusado_e_com_uac_negado_e_pulado() {
    let tudo = || {
        let arv = arvore_completa();
        arv.arquivo("Windows/Temp/w2.tmp", 40);
        arv
    };
    // Sem ajudante: nada começa e nada é gasto.
    let amb = Amb::novo(tudo(), Falso::novo());
    let a = amb.analisar();
    assert!(achar(&a.itens, "temporarios_windows").is_some());
    let e = amb.comecar(&a, &["temporarios_windows"]).0.unwrap_err();
    assert_eq!(e.codigo, CodigoErro::NaoImplementado);
    assert_eq!(e.item, Some(CodigoItem("temporarios_windows".into())));
    assert!(existe(&amb.arv.caminho("Windows/Temp/w.tmp")));
    assert_eq!(amb.total_historico(), 0);

    // Com ajudante, mas o Windows nega o administrador (UAC recusado).
    let admin = Arc::new(AdminDeTeste {
        disponivel: true,
        resposta: Err(FalhaAdmin::Negado),
        chamadas: Mutex::new(Vec::new()),
    });
    let amb = Amb::completo(tudo(), Falso::novo(), admin.clone(), relogio_futuro);
    let a = amb.analisar();
    let r = amb.limpar(&a, &["temporarios_windows", "temporarios_usuario"]);
    assert!(pulado(&r, "temporarios_windows", MotivoPulo::AdminNegado));
    assert!(apagado(&r, "temporarios_usuario").is_some());
    assert_eq!(
        admin.chamadas.lock().unwrap().clone(),
        ["temporarios_windows"]
    );
    assert!(existe(&amb.arv.caminho("Windows/Temp/w.tmp")));
    assert_eq!(r.bytes_liberados, 3_000, "o negado entrou na conta");
}

/// Dublê do ajudante que o usuário cancela enquanto o passo com administrador
/// roda: o passo termina (não se interrompe o ajudante), e só depois o pedido
/// de cancelar é visto.
struct AdminQueCancela {
    motor: Mutex<Option<Motor>>,
    id: Mutex<Option<IdOperacao>>,
    chamadas: Mutex<Vec<String>>,
}

impl Admin for AdminQueCancela {
    fn disponivel(&self) -> bool {
        true
    }

    fn executar(&self, codigo: &str) -> Result<u64, FalhaAdmin> {
        self.chamadas.lock().unwrap().push(codigo.to_string());
        let limite = Instant::now() + Duration::from_secs(10);
        let id = loop {
            if let Some(i) = self.id.lock().unwrap().clone() {
                break i;
            }
            assert!(Instant::now() < limite, "o id da limpeza não chegou");
            std::thread::sleep(Duration::from_millis(1));
        };
        let motor = self.motor.lock().unwrap().clone().unwrap();
        let _ = motor.cancelar(&id, &ColetorL::default());
        Ok(5_000)
    }
}

#[test]
fn caso9_cancelar_durante_o_passo_com_admin_termina_o_passo_e_nao_comeca_o_proximo() {
    let admin = Arc::new(AdminQueCancela {
        motor: Mutex::new(None),
        id: Mutex::new(None),
        chamadas: Mutex::new(Vec::new()),
    });
    let amb = Amb::completo(
        arvore_completa(),
        Falso::novo(),
        admin.clone(),
        relogio_futuro,
    );
    *admin.motor.lock().unwrap() = Some(amb.motor.clone());
    let a = amb.analisar();
    let cache = amb
        .arv
        .caminho("usuario/AppData/Local/Google/Chrome/User Data/Default/Cache");
    let antes_cache = hash_arvore(&cache);
    let temp_usuario = hash_arvore(&amb.arv.caminho("usuario/AppData/Local/Temp"));

    let c = Arc::new(ColetorL::default());
    let id = amb
        .motor
        .limpar(
            &amb.confirmado(
                &a,
                &["temporarios_windows", "cache_chrome", "temporarios_usuario"],
            ),
            c.clone(),
        )
        .unwrap()
        .limpeza_id;
    *admin.id.lock().unwrap() = Some(id.clone());
    c.esperar_final();

    let r = amb.motor.resultado_limpeza(&id).unwrap();
    assert!(r.invariantes_ok(), "{r:?}");
    assert_eq!(r.estado, EstadoOperacao::Cancelada);
    // O passo com administrador foi até o fim e está na conta.
    assert_eq!(
        admin.chamadas.lock().unwrap().clone(),
        ["temporarios_windows"]
    );
    assert!(apagado(&r, "temporarios_windows").is_some());
    assert_eq!(r.bytes_liberados, 5_000);
    // Nada começou depois dele.
    assert!(pulado(&r, "cache_chrome", MotivoPulo::Cancelado));
    assert!(pulado(&r, "temporarios_usuario", MotivoPulo::Cancelado));
    assert_eq!(hash_arvore(&cache), antes_cache);
    assert_eq!(
        hash_arvore(&amb.arv.caminho("usuario/AppData/Local/Temp")),
        temp_usuario
    );
    assert!(amb.motor.operacao_atual().is_none());
}

#[test]
fn caso7_passo_com_administrador_sem_confirmacao_nao_vira_negado() {
    let admin = Arc::new(AdminDeTeste {
        disponivel: true,
        resposta: Err(FalhaAdmin::Incerto),
        chamadas: Mutex::new(Vec::new()),
    });
    let amb = Amb::completo(arvore_completa(), Falso::novo(), admin, relogio_futuro);
    let a = amb.analisar();
    let r = amb.limpar(&a, &["temporarios_windows"]);
    assert!(pulado(
        &r,
        "temporarios_windows",
        MotivoPulo::ResultadoIncerto
    ));
    assert_eq!(r.bytes_liberados, 0);
}

#[test]
fn caso7_religar_hibernacao_so_pede_o_codigo_da_lista_e_negado_vira_admin_negado() {
    // Sem ajudante: admin_negado, o app segue.
    let amb = Amb::novo(arvore_completa(), Falso::novo());
    let e = amb.motor.religar_hibernacao().unwrap_err();
    assert_eq!(e.codigo, CodigoErro::AdminNegado);
    // Com ajudante: só o código `religar_hibernacao` é pedido.
    let admin = Arc::new(AdminDeTeste {
        disponivel: true,
        resposta: Ok(0),
        chamadas: Mutex::new(Vec::new()),
    });
    let amb = Amb::completo(
        arvore_completa(),
        Falso::novo(),
        admin.clone(),
        relogio_futuro,
    );
    amb.motor.religar_hibernacao().unwrap();
    assert_eq!(
        admin.chamadas.lock().unwrap().clone(),
        ["religar_hibernacao"]
    );
    // Permissão negada: admin_negado, e dá para tentar de novo.
    let admin = Arc::new(AdminDeTeste {
        disponivel: true,
        resposta: Err(FalhaAdmin::Negado),
        chamadas: Mutex::new(Vec::new()),
    });
    let amb = Amb::completo(
        arvore_completa(),
        Falso::novo(),
        admin.clone(),
        relogio_futuro,
    );
    for _ in 0..2 {
        let e = amb.motor.religar_hibernacao().unwrap_err();
        assert_eq!(e.codigo, CodigoErro::AdminNegado);
    }
    assert_eq!(admin.chamadas.lock().unwrap().len(), 2);
    // Começou e não dá para confirmar: resultado_incerto.
    let admin = Arc::new(AdminDeTeste {
        disponivel: true,
        resposta: Err(FalhaAdmin::Incerto),
        chamadas: Mutex::new(Vec::new()),
    });
    let amb = Amb::completo(arvore_completa(), Falso::novo(), admin, relogio_futuro);
    let e = amb.motor.religar_hibernacao().unwrap_err();
    assert_eq!(e.codigo, CodigoErro::ResultadoIncerto);
}

/// Dublê do ajudante que, durante o religar, tenta começar outras operações.
struct AdminReentrante {
    motor: Mutex<Option<Motor>>,
    pedido: Mutex<Option<PedidoLimpeza>>,
    resposta: Result<u64, FalhaAdmin>,
    vistos: Mutex<Vec<CodigoErro>>,
}

impl Admin for AdminReentrante {
    fn disponivel(&self) -> bool {
        true
    }

    fn executar(&self, _codigo: &str) -> Result<u64, FalhaAdmin> {
        let motor = self.motor.lock().unwrap().clone().unwrap();
        let mut v = self.vistos.lock().unwrap();
        // Um segundo religar e uma análise nova, no meio do primeiro.
        v.push(motor.religar_hibernacao().unwrap_err().codigo);
        let c = Arc::new(Coletor::default());
        v.push(motor.iniciar_analise(c).unwrap_err().codigo);
        // E uma limpeza (de uma análise que já existe).
        let pedido = self.pedido.lock().unwrap().clone().unwrap();
        v.push(
            motor
                .limpar(&pedido, Arc::new(ColetorL::default()))
                .unwrap_err()
                .codigo,
        );
        self.resposta
    }
}

#[test]
fn caso7_religar_hibernacao_reserva_a_vaga_e_solta_no_fim_mesmo_com_erro() {
    for resposta in [Ok(0), Err(FalhaAdmin::Negado)] {
        let admin = Arc::new(AdminReentrante {
            motor: Mutex::new(None),
            pedido: Mutex::new(None),
            resposta,
            vistos: Mutex::new(Vec::new()),
        });
        let amb = Amb::completo(
            arvore_completa(),
            Falso::novo(),
            admin.clone(),
            relogio_futuro,
        );
        *admin.motor.lock().unwrap() = Some(amb.motor.clone());
        let a = amb.analisar();
        *admin.pedido.lock().unwrap() = Some(amb.confirmado(&a, &["temporarios_usuario"]));
        let r = amb.motor.religar_hibernacao();
        assert_eq!(r.is_ok(), resposta.is_ok());
        assert_eq!(
            admin.vistos.lock().unwrap().clone(),
            [CodigoErro::JaExisteOperacaoEmAndamento; 3]
        );
        // A vaga foi solta: a limpeza e uma análise nova já podem começar.
        amb.limpar(&a, &["temporarios_usuario"]);
        let c = Arc::new(Coletor::default());
        amb.motor.iniciar_analise(c.clone()).unwrap();
        c.esperar_final();
    }
}

#[test]
fn caso7_lixeira_que_recusa_nunca_vira_apagar_de_vez() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    *amb.lixeira.enviar_ate.lock().unwrap() = Some(0);
    let r = amb.limpar(&a, &[&dl]);
    assert!(existe(
        &amb.arv.caminho("usuario/Downloads/instalador_velho.exe")
    ));
    assert!(pulado(&r, &dl, MotivoPulo::LixeiraRecusou));
    assert_eq!(r.bytes_enviados_lixeira, 0);
    assert_eq!(r.bytes_liberados, 0);
    assert_eq!(r.bytes_nao_apagados, 7_000);
}

#[test]
fn item_maior_que_a_lixeira_nao_e_enviado_e_fica_no_lugar() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    let arquivo = amb.arv.caminho("usuario/Downloads/instalador_velho.exe");
    let antes = foto(&arquivo);
    // 7_000 bytes não cabem em 90% de 7_000.
    *amb.lixeira.capacidade.lock().unwrap() = Some(7_000);
    let r = amb.limpar(&a, &[&dl]);
    assert!(pulado(&r, &dl, MotivoPulo::NaoCabeNaLixeira));
    assert!(!pulado(&r, &dl, MotivoPulo::LixeiraRecusou));
    assert!(
        amb.lixeira.chamadas.lock().unwrap().is_empty(),
        "nem tentou"
    );
    assert!(existe(&arquivo));
    assert_eq!(foto(&arquivo), antes, "conteúdo intacto");
    assert_eq!(r.bytes_enviados_lixeira + r.bytes_liberados, 0);
    assert_eq!(r.bytes_nao_apagados, 7_000);
    assert!(r.erros.is_empty(), "{r:?}");
}

#[test]
fn capacidade_ilegivel_na_duvida_nao_envia() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    *amb.lixeira.capacidade.lock().unwrap() = None;
    let r = amb.limpar(&a, &[&dl]);
    assert!(pulado(&r, &dl, MotivoPulo::NaoCabeNaLixeira));
    assert!(existe(
        &amb.arv.caminho("usuario/Downloads/instalador_velho.exe")
    ));
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
}

#[test]
fn item_que_cabe_com_folga_ainda_e_enviado() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    // 90% de 7_778 = 7_000,2: cabe no limite.
    *amb.lixeira.capacidade.lock().unwrap() = Some(7_778);
    let r = amb.limpar(&a, &[&dl]);
    assert!(r.pulados.is_empty(), "{r:?}");
    assert_eq!(r.bytes_enviados_lixeira, 7_000);
}

#[test]
fn lixeira_que_falha_mas_o_item_sumiu_vira_apagado_sem_lixeira() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    amb.lixeira.apagar_e_recusar.store(true, Ordering::Relaxed);
    let r = amb.limpar(&a, &[&dl]);
    assert!(!existe(
        &amb.arv.caminho("usuario/Downloads/instalador_velho.exe")
    ));
    let ap = apagado(&r, &dl).expect("o item sumiu: tem de constar como apagado");
    assert!(ap.sem_lixeira);
    assert_eq!(ap.destino, Destino::Definitivo);
    assert_eq!(ap.bytes_liberados, 7_000);
    assert_eq!(ap.bytes_enviados_lixeira, 0);
    // Nunca "ficou onde estava": nem pulado, nem erro, nem Lixeira.
    assert!(r.pulados.is_empty() && r.erros.is_empty(), "{r:?}");
    assert_eq!(r.bytes_enviados_lixeira, 0);
    assert_eq!(r.bytes_liberados, 7_000);
    assert_eq!(r.bytes_nao_apagados, 0);
    // O aviso não some depois: o histórico guarda a contagem.
    let p = amb
        .motor
        .historico(&PedidoHistorico {
            pagina: 1,
            por_pagina: None,
        })
        .unwrap();
    assert_eq!(p.limpezas[0].itens_sem_lixeira, 1);
    let guardada = amb.motor.resultado_limpeza(&r.limpeza_id).unwrap();
    assert!(guardada.apagados.iter().all(|x| x.sem_lixeira));
}

#[test]
fn pasta_removida_em_parte_pela_lixeira_divide_em_sem_lixeira_e_recusada() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "pasta_velha");
    let pasta = amb.arv.caminho("usuario/Downloads/pasta_velha");
    amb.arv
        .arquivo("usuario/Downloads/pasta_velha/outro.bin", 200);
    // Nova análise para a pasta já ter os dois arquivos (800 + 200).
    let a = amb.analisar();
    let dl2 = sub(&a, "downloads_antigos", "pasta_velha");
    let _ = dl;
    amb.lixeira
        .apagar_parte_e_recusar
        .store(true, Ordering::Relaxed);
    let r = amb.limpar(&a, &[&dl2]);
    assert!(existe(&pasta), "a pasta não sumiu inteira");
    let ap = apagado(&r, &dl2).expect("a parte que sumiu consta como apagada");
    assert!(ap.sem_lixeira);
    assert_eq!(ap.destino, Destino::Definitivo);
    assert_eq!(ap.arquivos_apagados, 1);
    assert!(ap.bytes_liberados == 800 || ap.bytes_liberados == 200);
    assert!(pulado(&r, &dl2, MotivoPulo::LixeiraRecusou));
    let p = r.pulados.iter().find(|p| p.codigo.0 == dl2).unwrap();
    assert_eq!(p.arquivos_pulados, 1);
    assert_eq!(ap.bytes_liberados + p.bytes_nao_apagados, 1_000);
    assert_eq!(r.bytes_enviados_lixeira, 0);
    assert!(r.erros.is_empty(), "{r:?}");
}

#[test]
fn sem_lixeira_exige_destino_definitivo() {
    let ok = ItemApagado {
        codigo: CodigoItem("x".into()),
        item_pai: None,
        nome: "x".into(),
        destino: Destino::Lixeira,
        arquivos_apagados: 1,
        bytes_liberados: 0,
        bytes_enviados_lixeira: 5,
        sem_lixeira: false,
    };
    assert!(ok.invariantes_ok());
    assert!(!ItemApagado {
        sem_lixeira: true,
        ..ok
    }
    .invariantes_ok());
}

/// Prova na CI (Windows de verdade): com a Lixeira do volume em 1 MB e um item
/// de 3 MB, o motor lê a capacidade real, NÃO envia, o arquivo fica com o
/// conteúdo intacto e o resultado é `nao_cabe_na_lixeira`. É uma asserção:
/// se o item sumir, a CI falha. O envio em si usa o dublê, para nada ir à
/// Lixeira de verdade; só a capacidade vem do Windows.
#[cfg(windows)]
#[test]
#[ignore = "mexe numa preferência da Lixeira e só roda na CI"]
fn real_lixeira_item_maior_que_a_lixeira_do_volume_nao_e_enviado() {
    use crate::analise::lixeira::reg_teste::{ligar, Cenario};
    use crate::analise::lixeira::{Lixeira, LixeiraReal, Recusou};
    if std::env::var_os("GITHUB_ACTIONS").is_none() {
        eprintln!("fora da CI: pulado (mexeria numa preferência do Windows)");
        return;
    }

    /// Envia pelo dublê, mas lê a capacidade da Lixeira real.
    struct CapacidadeReal(Arc<LixeiraDeTeste>);
    impl Lixeira for CapacidadeReal {
        fn enviar(&self, c: &Path) -> Result<(), Recusou> {
            self.0.enviar(c)
        }
        fn esvaziar(&self, d: &Path) -> Result<(), Recusou> {
            self.0.esvaziar(d)
        }
        fn capacidade_bytes(&self, c: &Path) -> Option<u64> {
            LixeiraReal.capacidade_bytes(c)
        }
    }

    let arv = arvore_completa();
    let grande = arv.arquivo("usuario/Downloads/grande_demais.bin", 3 * 1024 * 1024);
    let antes = foto(&grande);
    let _liga = ligar(Cenario::MaiorQueALixeira, arv.raiz());
    assert_eq!(
        LixeiraReal.capacidade_bytes(arv.raiz()),
        Some(1024 * 1024),
        "a capacidade lida tem de ser a da CI (1 MB)"
    );

    let hist = tempfile::tempdir().unwrap();
    let dubla = Arc::new(LixeiraDeTeste::novo(arv.raiz()));
    let motor = Motor::novo_com_dubles(
        arv.raizes(),
        Falso::com_programas(programas_falsos()),
        relogio_futuro,
        Arc::new(CapacidadeReal(dubla.clone())),
        Arc::new(AdminIndisponivel),
        Arc::new(Armazenamento::novo(hist.path().join("app"))),
    );
    let c = Arc::new(Coletor::default());
    let id = motor.iniciar_analise(c.clone()).unwrap().analise_id;
    let a = esperar(&motor, &id).unwrap();
    c.esperar_final();
    let grande_cod = sub(&a, "downloads_antigos", "grande_demais");
    let cl = Arc::new(ColetorL::default());
    let mut confirmado = pedido(&a, &[&grande_cod]);
    motor.previa_de_teste(&mut confirmado);
    let lid = motor.limpar(&confirmado, cl.clone()).unwrap().limpeza_id;
    cl.esperar_final();
    let r = motor.resultado_limpeza(&lid).unwrap();

    assert!(existe(&grande), "o arquivo grande não pode sumir");
    assert_eq!(foto(&grande), antes, "o conteúdo tem de estar intacto");
    assert!(
        pulado(&r, &grande_cod, MotivoPulo::NaoCabeNaLixeira),
        "{r:?}"
    );
    assert!(
        dubla.chamadas.lock().unwrap().is_empty(),
        "nem tentou enviar"
    );
    assert!(r.apagados.is_empty() && r.erros.is_empty(), "{r:?}");
}

/// Pânico no meio da limpeza (aqui, dentro da Lixeira): a operação vira
/// `falhou`, a operação atual é liberada e a próxima limpeza roda. Em
/// `cargo test --release` isto vale sem `panic = "abort"`.
#[test]
fn panico_na_limpeza_vira_falhou_e_libera_a_proxima() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    let arquivo = amb.arv.caminho("usuario/Downloads/instalador_velho.exe");

    amb.lixeira.entrar_em_panico.store(true, Ordering::Relaxed);
    let (r, c) = amb.comecar(&a, &[&dl]);
    let id = r.expect("a limpeza devia ser aceita");
    let eventos = c.esperar_final();
    assert_eq!(eventos.last().unwrap().estado, EstadoOperacao::Falhou);
    let res = amb.motor.resultado_limpeza(&id).unwrap();
    assert_eq!(res.estado, EstadoOperacao::Falhou);
    assert!(
        res.erros
            .iter()
            .any(|e| e.codigo.0 == "limpeza" && e.erro == CodigoErro::Interno),
        "{res:?}"
    );
    assert!(
        amb.motor.operacao_atual().is_none(),
        "a operação foi liberada"
    );
    assert!(existe(&arquivo), "o pânico não pode apagar nada");

    // Liberada: uma nova análise e uma nova limpeza rodam normalmente.
    amb.lixeira.entrar_em_panico.store(false, Ordering::Relaxed);
    let a2 = amb.analisar();
    let dl2 = sub(&a2, "downloads_antigos", "instalador_velho");
    let r2 = amb.limpar(&a2, &[&dl2]);
    assert_eq!(r2.estado, EstadoOperacao::Concluida);
    assert!(!existe(&arquivo));
}

// ---------------------------------------------------------------------------
// Caso 8: navegador aberto
// ---------------------------------------------------------------------------

#[test]
fn caso8_navegador_aberto_bloqueia_e_reaberto_pula() {
    // Aberto na análise: o item vem bloqueado e o pedido é recusado.
    let amb = amb_completo();
    amb.sistema.abrir("chrome.exe");
    let a = amb.analisar();
    assert!(achar(&a.itens, "cache_chrome").unwrap().bloqueio.is_some());
    assert_eq!(
        amb.recusada(&a, &["cache_chrome"]),
        CodigoErro::ItemBloqueado
    );
    assert_eq!(amb.total_historico(), 0);

    // Fechado na análise e reaberto antes de limpar: pula, cache intacto.
    let amb = amb_completo();
    let a = amb.analisar();
    let cache = amb
        .arv
        .caminho("usuario/AppData/Local/Google/Chrome/User Data/Default/Cache");
    let antes = hash_arvore(&cache);
    amb.sistema.abrir("chrome.exe");
    let r = amb.limpar(&a, &["cache_chrome"]);
    assert!(pulado(&r, "cache_chrome", MotivoPulo::NavegadorAberto));
    assert_eq!(hash_arvore(&cache), antes);
    assert_eq!(r.bytes_liberados, 0);
}

#[test]
fn caso8_sem_lista_de_processos_o_que_depende_dela_e_bloqueado() {
    let amb = amb_completo();
    let a = amb.analisar();
    amb.sistema.falhar_processos(true);
    let cache = amb
        .arv
        .caminho("usuario/AppData/Local/Google/Chrome/User Data/Default/Cache");
    let antes = hash_arvore(&cache);
    let resto = sub(&a, "restos_programas", "ProgramaSumido");
    let r = amb.limpar(&a, &["cache_chrome", &resto, "temporarios_usuario"]);
    assert!(pulado(&r, "cache_chrome", MotivoPulo::NavegadorAberto));
    assert!(pulado(&r, &resto, MotivoPulo::EmUso));
    assert_eq!(hash_arvore(&cache), antes);
    assert!(existe(
        &amb.arv
            .caminho("usuario/AppData/Roaming/ProgramaSumido/dados.bin")
    ));
    // O que não depende da lista continua saindo.
    assert!(apagado(&r, "temporarios_usuario").is_some());
}

// ---------------------------------------------------------------------------
// Caso 9: cancelar no meio
// ---------------------------------------------------------------------------

#[test]
fn caso9_cancelar_na_conferencia_do_ultimo_item_termina_como_cancelada() {
    let Irmaos { amb, sai, .. } = irmaos_restos();
    let a = amb.analisar();
    let codigo = sub(&a, "restos_programas", "ResBb");
    let antes = hash_arvore(&sai);

    let id_celula: Arc<Mutex<Option<IdOperacao>>> = Arc::default();
    let motor = amb.motor.clone();
    let celula = id_celula.clone();
    *amb.sistema.gancho.lock().unwrap() = Some(Arc::new(move || {
        let limite = Instant::now() + Duration::from_secs(10);
        let id = loop {
            if let Some(i) = celula.lock().unwrap().clone() {
                break i;
            }
            assert!(Instant::now() < limite, "o id da limpeza não chegou");
            std::thread::sleep(Duration::from_millis(1));
        };
        let _ = motor.cancelar(&id, &ColetorL::default());
    }));

    let c = Arc::new(ColetorL::default());
    let id = amb
        .motor
        .limpar(&amb.confirmado(&a, &[&codigo]), c.clone())
        .unwrap()
        .limpeza_id;
    *id_celula.lock().unwrap() = Some(id.clone());
    c.esperar_final();

    let r = amb.motor.resultado_limpeza(&id).unwrap();
    assert!(r.invariantes_ok(), "{r:?}");
    assert_eq!(r.estado, EstadoOperacao::Cancelada, "{r:?}");
    assert_eq!(hash_arvore(&sai), antes);
}

#[test]
fn caso9_cancelar_no_meio_para_e_devolve_o_que_foi_feito() {
    let amb = amb_completo();
    let a = amb.analisar();
    let cache = amb
        .arv
        .caminho("usuario/AppData/Local/Google/Chrome/User Data/Default/Cache");
    let antes_cache = hash_arvore(&cache);

    let id_celula: Arc<Mutex<Option<IdOperacao>>> = Arc::default();
    let motor = amb.motor.clone();
    let celula = id_celula.clone();
    *amb.sistema.gancho.lock().unwrap() = Some(Arc::new(move || {
        let limite = Instant::now() + Duration::from_secs(10);
        let id = loop {
            if let Some(i) = celula.lock().unwrap().clone() {
                break i;
            }
            assert!(Instant::now() < limite, "o id da limpeza não chegou");
            std::thread::sleep(Duration::from_millis(1));
        };
        let _ = motor.cancelar(&id, &ColetorL::default());
    }));

    let inicio = Instant::now();
    let c = Arc::new(ColetorL::default());
    let id = amb
        .motor
        .limpar(
            &amb.confirmado(&a, &["temporarios_usuario", "cache_chrome"]),
            c.clone(),
        )
        .unwrap()
        .limpeza_id;
    *id_celula.lock().unwrap() = Some(id.clone());
    let eventos = c.esperar_final();
    assert!(
        inicio.elapsed() < Duration::from_secs(5),
        "demorou para parar"
    );
    assert_eq!(eventos.last().unwrap().estado, EstadoOperacao::Cancelada);

    let r = amb.motor.resultado_limpeza(&id).unwrap();
    assert!(r.invariantes_ok(), "{r:?}");
    assert_eq!(r.estado, EstadoOperacao::Cancelada);
    assert!(apagado(&r, "temporarios_usuario").is_some());
    assert!(pulado(&r, "cache_chrome", MotivoPulo::Cancelado));
    assert_eq!(r.bytes_liberados, 3_000);
    assert_eq!(r.bytes_nao_apagados, 4_100);
    // Nada foi apagado depois do cancelamento.
    assert_eq!(hash_arvore(&cache), antes_cache);
    // Vai para o histórico como cancelada.
    let guardada = amb.historico.buscar(&id).unwrap().unwrap();
    assert_eq!(guardada.estado, EstadoOperacao::Cancelada);
    assert!(amb.motor.operacao_atual().is_none());
}

// ---------------------------------------------------------------------------
// Caso 10: onde o histórico mora
// ---------------------------------------------------------------------------

#[test]
fn caso10_o_historico_fica_na_pasta_do_app() {
    let amb = amb_completo();
    let a = amb.analisar();
    amb.limpar(&a, &["temporarios_usuario"]);
    let p = amb
        .motor
        .historico(&PedidoHistorico {
            pagina: 1,
            por_pagina: None,
        })
        .unwrap();
    assert_eq!(p.total, 1);
    assert!(amb.hist.path().join("app").join("historico.json").is_file());
}

// ---------------------------------------------------------------------------
// Caso 11: duas limpezas juntas
// ---------------------------------------------------------------------------

#[test]
fn caso11_segunda_limpeza_junto_com_a_primeira_e_recusada() {
    let amb = amb_completo();
    let a1 = amb.analisar();
    let a2 = amb.analisar();
    let (entrou_tx, entrou_rx) = mpsc::channel::<()>();
    let (solta_tx, solta_rx) = mpsc::channel::<()>();
    let entrou_tx = Mutex::new(entrou_tx);
    let solta_rx = Mutex::new(solta_rx);
    *amb.sistema.gancho.lock().unwrap() = Some(Arc::new(move || {
        let _ = entrou_tx.lock().unwrap().send(());
        let _ = solta_rx
            .lock()
            .unwrap()
            .recv_timeout(Duration::from_secs(20));
    }));

    let (r1, c1) = amb.comecar(&a1, &["cache_chrome"]);
    let id1 = r1.unwrap();
    entrou_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("a primeira limpeza não chegou ao ponto de espera");
    *amb.sistema.gancho.lock().unwrap() = None;

    assert_eq!(
        amb.recusada(&a2, &["temporarios_usuario"]),
        CodigoErro::JaExisteOperacaoEmAndamento
    );
    let atual = amb.motor.operacao_atual().expect("há uma limpeza rodando");
    assert_eq!(atual.tipo, TipoOperacao::Limpeza);
    assert_eq!(atual.operacao_id, id1);
    // O resultado de uma limpeza que ainda roda tem código próprio.
    assert_eq!(
        amb.motor.resultado_limpeza(&id1).unwrap_err().codigo,
        CodigoErro::LimpezaEmAndamento
    );
    assert!(existe(&amb.arv.caminho("usuario/AppData/Local/Temp/a.tmp")));

    solta_tx.send(()).unwrap();
    c1.esperar_final();
    assert_eq!(amb.total_historico(), 1);
    // A análise da recusada não foi gasta; a da primeira já foi.
    assert_eq!(
        amb.recusada(&a1, &["cache_npm"]),
        CodigoErro::AnaliseJaUsada
    );
    let r2 = amb.limpar(&a2, &["temporarios_usuario"]);
    assert_eq!(r2.estado, EstadoOperacao::Concluida);
    assert_eq!(amb.total_historico(), 2);
}

// ---------------------------------------------------------------------------
// Caso 12: pasta de compilação / node_modules conferidas na hora de limpar
// ---------------------------------------------------------------------------

fn amb_compilacao() -> (Amb, Analise, String, PathBuf) {
    let amb = Amb::novo(
        Arvore::nova(),
        Falso::com_git(Git::Lista(vec!["target".into()])),
    );
    amb.arv.arquivo("usuario/Documents/pc_um/Cargo.toml", 30);
    let alvo = amb
        .arv
        .arquivo("usuario/Documents/pc_um/target/x.bin", 60_000);
    let a = amb.analisar();
    let codigo = sub(&a, "pastas_compilacao", "pc_um");
    (amb, a, codigo, alvo)
}

#[test]
fn caso12_compilacao_sem_arquivo_de_projeto_na_hora_de_limpar_e_pulada() {
    let (amb, a, codigo, alvo) = amb_compilacao();
    fs::remove_file(amb.arv.caminho("usuario/Documents/pc_um/Cargo.toml")).unwrap();
    let r = amb.limpar(&a, &[&codigo]);
    assert!(pulado(&r, &codigo, MotivoPulo::NaoEhDeProjeto));
    assert!(existe(&alvo));
    assert_eq!(r.bytes_liberados, 0);
}

#[test]
fn caso12_git_versionando_ou_falhando_nao_apaga() {
    for resposta in [Some(true), None] {
        let (amb, a, codigo, alvo) = amb_compilacao();
        *amb.sistema.versionados.lock().unwrap() = resposta;
        let r = amb.limpar(&a, &[&codigo]);
        assert!(
            pulado(&r, &codigo, MotivoPulo::NaoEhDeProjeto),
            "{resposta:?}"
        );
        assert!(existe(&alvo));
    }
}

#[test]
fn caso12_compilacao_com_projeto_e_git_ignorando_e_apagada() {
    let (amb, a, codigo, alvo) = amb_compilacao();
    let r = amb.limpar(&a, &[&codigo]);
    assert!(!existe(&alvo));
    assert!(existe(
        &amb.arv.caminho("usuario/Documents/pc_um/Cargo.toml")
    ));
    assert_eq!(r.bytes_liberados, 60_000);
    assert_eq!(apagado(&r, &codigo).unwrap().destino, Destino::Definitivo);
}

#[test]
fn caso12_arquivo_versionado_dentro_da_pasta_com_git_de_verdade() {
    precisa_de_git!();
    let amb = Amb::novo(Arvore::nova(), Falso::com_git(Git::Real));
    amb.arv.arquivo("usuario/Documents/pg_um/Cargo.toml", 30);
    amb.arv.arquivo("usuario/Documents/pg_um/.gitignore", 8);
    fs::write(
        amb.arv.caminho("usuario/Documents/pg_um/.gitignore"),
        "target\n",
    )
    .unwrap();
    let alvo = amb
        .arv
        .arquivo("usuario/Documents/pg_um/target/x.bin", 60_000);
    let projeto = amb.arv.caminho("usuario/Documents/pg_um");
    git_init(&projeto);
    let a = amb.analisar();
    let codigo = sub(&a, "pastas_compilacao", "pg_um");
    // Depois da análise, alguém versiona um arquivo da pasta (à força).
    let st = Command::new("git")
        .arg("-C")
        .arg(&projeto)
        .args(["add", "-f", "target/x.bin"])
        .status()
        .unwrap();
    assert!(st.success());
    let r = amb.limpar(&a, &[&codigo]);
    assert!(pulado(&r, &codigo, MotivoPulo::NaoEhDeProjeto));
    assert!(existe(&alvo));
}

#[test]
fn caso12_node_modules_de_projeto_mexido_depois_da_analise_fica() {
    let amb = Amb::novo(
        Arvore::nova(),
        Falso::com_git(Git::Lista(vec!["node_modules".into()])),
    );
    amb.arv.arquivo("usuario/Documents/js/package.json", 20);
    let fonte = amb.arv.arquivo("usuario/Documents/js/index.js", 20);
    let modulo = amb
        .arv
        .arquivo("usuario/Documents/js/node_modules/m/i.js", 5_000);
    let a = amb.analisar();
    let codigo = sub(&a, "node_modules_parados", "js");
    // Depois da análise, a pessoa volta a mexer no projeto.
    let f = fs::OpenOptions::new().write(true).open(&fonte).unwrap();
    f.set_modified(relogio_futuro() - Duration::from_secs(3_600))
        .unwrap();
    drop(f);
    let r = amb.limpar(&a, &[&codigo]);
    assert!(pulado(&r, &codigo, MotivoPulo::Recente));
    assert!(existe(&modulo));
    assert_eq!(r.bytes_liberados, 0);
}

// ---------------------------------------------------------------------------
// Caso 12: quais pastas de projeto entram na lista
// ---------------------------------------------------------------------------

/// Um projeto Rust em `pc` e um JavaScript parado em `js`, mais `extras`.
fn amb_selecao(extras: &[&str]) -> (Amb, Analise) {
    let amb = Amb::novo(
        Arvore::nova(),
        Falso::com_git(Git::Lista(vec!["target".into(), "node_modules".into()])),
    );
    for f in [
        "pc/Cargo.toml",
        "pc/target/x.bin",
        "js/package.json",
        "js/node_modules/m/i.js",
    ]
    .iter()
    .chain(extras)
    {
        amb.arv.arquivo(&format!("usuario/Documents/{f}"), 100);
    }
    let a = amb.analisar();
    (amb, a)
}

fn na_lista(a: &Analise, item: &str, projeto: &str) -> bool {
    achar(&a.itens, item).is_some_and(|i| i.sub_itens.iter().any(|s| s.nome.contains(projeto)))
}

#[test]
fn caso12_selecao_git_pasta_na_raiz() {
    let (_amb, a) = amb_selecao(&["pc/target/.git/HEAD", "js/node_modules/.git/HEAD"]);
    assert!(!na_lista(&a, "pastas_compilacao", "pc"));
    assert!(!na_lista(&a, "node_modules_parados", "js"));
}

#[test]
fn caso12_selecao_git_pasta_em_pacote() {
    let (_amb, a) = amb_selecao(&["js/node_modules/@e/p/.git/HEAD"]);
    assert!(!na_lista(&a, "node_modules_parados", "js"));
    assert!(na_lista(&a, "pastas_compilacao", "pc"));
}

#[test]
fn caso12_selecao_git_arquivo() {
    let (_amb, a) = amb_selecao(&["pc/target/a/b/.GIT", "js/node_modules/m/.git"]);
    assert!(!na_lista(&a, "pastas_compilacao", "pc"));
    assert!(!na_lista(&a, "node_modules_parados", "js"));
}

#[test]
fn caso12_selecao_formas_de_repositorio() {
    // Na própria pasta e dentro de um pacote.
    let (_amb, a) = amb_selecao(&[
        "pc/target/HEAD",
        "pc/target/objects/o",
        "pc/target/refs/heads/main",
        "js/node_modules/m/r/head",
        "js/node_modules/m/r/Objects/o",
        "js/node_modules/m/r/refs/heads/main",
    ]);
    assert!(!na_lista(&a, "pastas_compilacao", "pc"));
    assert!(!na_lista(&a, "node_modules_parados", "js"));
    // Só parte disso é uma pasta comum.
    let (_amb, a) = amb_selecao(&["pc/target/HEAD", "pc/target/objects/o", "pc/target/refs"]);
    assert!(na_lista(&a, "pastas_compilacao", "pc"));
}

#[test]
fn caso12_selecao_conferida_de_novo_na_limpeza() {
    for extra in [
        &["pc/target/z/.git/HEAD", "js/node_modules/m/z/.git/HEAD"][..],
        &["pc/target/z/.git", "js/node_modules/m/.Git"],
        &[
            "pc/target/z/HEAD",
            "pc/target/z/objects/o",
            "pc/target/z/refs/r",
            "js/node_modules/m/HEAD",
            "js/node_modules/m/objects/o",
            "js/node_modules/m/refs/r",
        ],
    ] {
        let (amb, a) = amb_selecao(&[]);
        let pc = sub(&a, "pastas_compilacao", "pc");
        let js = sub(&a, "node_modules_parados", "js");
        // Entra depois da análise.
        for f in extra {
            amb.arv.arquivo(&format!("usuario/Documents/{f}"), 10);
        }
        let docs = amb.arv.caminho("usuario/Documents");
        let antes = hash_arvore(&docs);
        let r = amb.limpar(&a, &[&pc, &js]);
        assert!(pulado(&r, &pc, MotivoPulo::NaoEhDeProjeto));
        assert!(pulado(&r, &js, MotivoPulo::NaoEhDeProjeto));
        assert_eq!(hash_arvore(&docs), antes);
        assert_eq!(r.bytes_liberados, 0);
    }
}

#[test]
fn caso12_selecao_pastas_comuns() {
    let (amb, a) = amb_selecao(&["js/node_modules/m/.gitignore", "pc/target/.github/x"]);
    let pc = sub(&a, "pastas_compilacao", "pc");
    let js = sub(&a, "node_modules_parados", "js");
    amb.limpar(&a, &[&pc, &js]);
    assert!(!existe(&amb.arv.caminho("usuario/Documents/pc/target")));
    assert!(!existe(
        &amb.arv.caminho("usuario/Documents/js/node_modules")
    ));
}

// ---------------------------------------------------------------------------
// Caso 13, E21 e E2: códigos inválidos
// ---------------------------------------------------------------------------

#[test]
fn caso13_codigo_invalido_outro_tipo_e_caminho_livre_nada_e_apagado() {
    let amb = amb_completo();
    let a = amb.analisar();
    let antes = hash_arvore(amb.arv.raiz());

    for codigo in [
        "nao_existe",
        "C:\\Windows\\System32",
        "usuario/Downloads/instalador_velho.exe",
        "../fora",
        "",
    ] {
        assert_eq!(
            amb.recusada(&a, &["temporarios_usuario", codigo]),
            CodigoErro::ItemDesconhecido,
            "{codigo:?}"
        );
    }
    // Outro tipo: item só para saber.
    let so_saber = a
        .itens
        .iter()
        .find(|i| i.grupo == Grupo::SoParaSaber)
        .expect("a análise de teste tem um item só para saber");
    assert_eq!(
        amb.recusada(&a, &[so_saber.codigo.0.as_str()]),
        CodigoErro::ItemNaoLimpavel
    );
    assert_eq!(hash_arvore(amb.arv.raiz()), antes);
    assert_eq!(amb.total_historico(), 0);
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
    // As recusas não gastaram a análise.
    let r = amb.limpar(&a, &["temporarios_usuario"]);
    assert_eq!(r.estado, EstadoOperacao::Concluida);
}

#[test]
fn e21_sub_item_de_outra_analise_recusa_o_pedido_inteiro() {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv.arquivo("usuario/Downloads/dl_a.bin", 100);
    amb.arv.arquivo("usuario/Downloads/dl_b.bin", 200);
    amb.arv.arquivo("usuario/Downloads/dl_c.bin", 300);
    let a = amb.analisar();
    amb.arv.arquivo("usuario/Downloads/dl_d.bin", 400);
    let b = amb.analisar();
    // O quarto sub-item só existe na análise B.
    let so_na_b = format!("downloads_antigos_{:02}", 4);
    assert!(b.unidade(&CodigoItem(so_na_b.clone())).is_some());
    assert!(a.unidade(&CodigoItem(so_na_b.clone())).is_none());
    let antes = hash_arvore(amb.arv.raiz());
    let valido = sub(&a, "downloads_antigos", "dl_a");
    assert_eq!(
        amb.recusada(&a, &[&valido, &so_na_b]),
        CodigoErro::ItemDesconhecido
    );
    assert_eq!(hash_arvore(amb.arv.raiz()), antes);
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
}

#[test]
fn e1_e2_e3_analise_expirada_inexistente_e_sem_confirmacao() {
    thread_local! {
        static DESLOCAMENTO: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    }
    fn relogio_deslocado() -> SystemTime {
        futuro() + Duration::from_secs(DESLOCAMENTO.with(std::cell::Cell::get))
    }
    let amb = Amb::completo(
        arvore_completa(),
        Falso::novo(),
        Arc::new(AdminIndisponivel),
        relogio_deslocado,
    );
    let a = amb.analisar();
    let antes = hash_arvore(amb.arv.raiz());

    // E3: sem confirmação nunca apaga; valor diferente do mostrado também não.
    let mut p = pedido(&a, &["temporarios_usuario"]);
    p.confirmacao.confirmado = false;
    let e = amb
        .motor
        .limpar(&p, Arc::new(ColetorL::default()))
        .unwrap_err();
    assert_eq!(e.codigo, CodigoErro::ConfirmacaoAusente);
    let mut p = pedido(&a, &["temporarios_usuario"]);
    p.confirmacao.bytes_exibidos += 1;
    let e = amb
        .motor
        .limpar(&p, Arc::new(ColetorL::default()))
        .unwrap_err();
    assert_eq!(e.codigo, CodigoErro::ConfirmacaoDivergente);
    assert_eq!(amb.recusada(&a, &[]), CodigoErro::NenhumItemSelecionado);

    // E2: análise que não existe.
    let mut p = pedido(&a, &["temporarios_usuario"]);
    p.analise_id = IdOperacao("nao-existe".into());
    let e = amb
        .motor
        .limpar(&p, Arc::new(ColetorL::default()))
        .unwrap_err();
    assert_eq!(e.codigo, CodigoErro::AnaliseNaoEncontrada);

    // E1: passaram mais de 30 minutos.
    DESLOCAMENTO.with(|d| d.set(31 * 60));
    assert_eq!(
        amb.recusada(&a, &["temporarios_usuario"]),
        CodigoErro::AnaliseExpirada
    );
    assert_eq!(hash_arvore(amb.arv.raiz()), antes);
    assert_eq!(amb.total_historico(), 0);
}

// ---------------------------------------------------------------------------
// E5 e E7: o espaço medido e o destino
// ---------------------------------------------------------------------------

#[test]
fn e5_anunciado_e_liberado_ficam_a_menos_de_5_por_cento() {
    let amb = amb_completo();
    let a = amb.analisar();
    let r = amb.limpar(
        &a,
        &[
            "temporarios_usuario",
            "cache_chrome",
            "cache_npm",
            "relatorios_erro",
        ],
    );
    assert_eq!(r.bytes_anunciados, 3_000 + 4_100 + 3_000 + 500);
    let dif = r.bytes_anunciados.abs_diff(r.bytes_liberados);
    assert!(dif * 100 < r.bytes_anunciados * 5, "{r:?}");
    assert_eq!(r.bytes_enviados_lixeira, 0);
    // E o disco confere: não sobrou arquivo nessas pastas.
    assert!(!existe(
        &amb.arv
            .caminho("usuario/AppData/Local/npm-cache/p/pacote.tgz")
    ));
    assert!(!existe(
        &amb.arv.caminho("usuario/AppData/Local/Temp/a.tmp")
    ));
}

#[test]
fn e7_downloads_e_restos_vao_para_a_lixeira_e_caches_saem_de_vez() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    let resto = sub(&a, "restos_programas", "ProgramaSumido");
    let r = amb.limpar(&a, &[&dl, &resto, "temporarios_usuario"]);

    let d = apagado(&r, &dl).unwrap();
    assert_eq!(d.destino, Destino::Lixeira);
    assert_eq!((d.bytes_liberados, d.bytes_enviados_lixeira), (0, 7_000));
    let x = apagado(&r, &resto).unwrap();
    assert_eq!(x.destino, Destino::Lixeira);
    assert_eq!(x.bytes_enviados_lixeira, 2 * MIB);
    let t = apagado(&r, "temporarios_usuario").unwrap();
    assert_eq!(t.destino, Destino::Definitivo);
    assert_eq!((t.bytes_liberados, t.bytes_enviados_lixeira), (3_000, 0));

    assert_eq!(*amb.lixeira.chamadas.lock().unwrap(), ["enviar", "enviar"]);
    assert_eq!(na_lixeira(&amb.arv).len(), 2, "recuperáveis na Lixeira");
    assert!(!existe(
        &amb.arv.caminho("usuario/Downloads/instalador_velho.exe")
    ));
    // O que é definitivo não foi para a Lixeira.
    assert_eq!(r.bytes_liberados, 3_000);
    assert_eq!(r.bytes_enviados_lixeira, 7_000 + 2 * MIB);
}

// ---------------------------------------------------------------------------
// E8 e E9: nada para limpar e arquivo que sumiu
// ---------------------------------------------------------------------------

#[test]
fn e8_item_ja_limpo_mostra_zero_e_limpar_duas_vezes_nao_falha() {
    let amb = amb_completo();
    // Duas análises feitas antes de qualquer limpeza.
    let a = amb.analisar();
    let b = amb.analisar();
    let r1 = amb.limpar(&a, &["temporarios_usuario"]);
    assert_eq!(r1.bytes_liberados, 3_000);
    // A segunda já encontra o item limpo: zero, sem erro e sem pulo.
    let r2 = amb.limpar(&b, &["temporarios_usuario"]);
    assert_eq!(r2.estado, EstadoOperacao::Concluida);
    assert_eq!(r2.bytes_liberados, 0);
    assert_eq!(r2.bytes_nao_apagados, 0);
    assert!(r2.erros.is_empty(), "{r2:?}");
    assert!(existe(&amb.arv.caminho("usuario/AppData/Local/Temp")));
    // Uma análise nova mostra o item zerado (ou não o lista).
    let c = amb.analisar();
    let tam = achar(&c.itens, "temporarios_usuario").map_or(0, |i| i.tamanho_bytes);
    assert_eq!(tam, 0);
}

#[test]
fn e9_arquivo_que_sumiu_entre_a_analise_e_a_limpeza_nao_e_erro() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    fs::remove_file(amb.arv.caminho("usuario/Downloads/instalador_velho.exe")).unwrap();
    fs::remove_file(amb.arv.caminho("usuario/AppData/Local/Temp/a.tmp")).unwrap();
    let r = amb.limpar(&a, &[&dl, "temporarios_usuario"]);
    assert!(r.erros.is_empty(), "{r:?}");
    let p = r.pulados.iter().find(|p| p.codigo.0 == dl).unwrap();
    assert_eq!((p.arquivos_pulados, p.bytes_nao_apagados), (0, 0));
    assert_eq!(p.motivo, MotivoPulo::JaNaoExiste);
    // O que sumiu não entra em soma nenhuma; o resto do item sai.
    assert_eq!(r.bytes_enviados_lixeira, 0);
    assert_eq!(r.bytes_nao_apagados, 0);
    assert_eq!(r.bytes_liberados, 2_000);
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
}

// ---------------------------------------------------------------------------
// E18: nenhum caminho nem nome vai para o histórico ou o registro
// ---------------------------------------------------------------------------

fn ler_tudo(dir: &Path, saida: &mut String) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            ler_tudo(&p, saida);
        } else {
            saida.push_str(&String::from_utf8_lossy(&fs::read(&p).unwrap()));
        }
    }
}

#[test]
fn e18_nem_caminho_nem_nome_de_arquivo_vao_para_historico_ou_registro() {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv.arquivo("usuario/Downloads/zq_marcador_um.bin", 100);
    amb.arv
        .arquivo("usuario/Downloads/zq_marcador_dois.bin", 200);
    amb.arv
        .arquivo("usuario/Downloads/zq_marcador_tres.bin", 300);
    amb.arv.arquivo(
        "usuario/AppData/Local/Temp/zq_marcador_tmp/zq_marcador_a.tmp",
        50,
    );
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "zq_marcador_dois");
    let r = amb.limpar(&a, &[&dl, "temporarios_usuario"]);
    // Na memória o nome é o real; no histórico só código e item de origem.
    assert!(r.apagados.iter().any(|x| x.nome.contains("zq_marcador")));

    let mut tudo = String::new();
    ler_tudo(amb.hist.path(), &mut tudo);
    assert!(tudo.contains("downloads_antigos"));
    let raiz_nome = amb
        .arv
        .raiz()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let log = registro::capturado().join("\n");
    for texto in [&tudo, &log] {
        assert!(!texto.contains("zq_marcador"), "nome de arquivo vazou");
        assert!(!texto.contains(&raiz_nome), "caminho vazou");
        assert!(!texto.contains("\\usuario"), "pasta do usuário vazou");
        assert!(!texto.contains("/usuario"), "pasta do usuário vazou");
    }
    // Ao ler de volta, o nome é o do item de origem.
    let volta = amb.historico.buscar(&r.limpeza_id).unwrap().unwrap();
    let d = volta.apagados.iter().find(|x| x.codigo.0 == dl).unwrap();
    assert_eq!(d.nome, "Downloads antigos");
    assert_eq!(d.item_pai, Some(CodigoItem("downloads_antigos".into())));
    let t = apagado(&volta, "temporarios_usuario").unwrap();
    assert_eq!(t.nome, "Arquivos temporários");
}

// ---------------------------------------------------------------------------
// E20: um sub-item só mexe nele mesmo
// ---------------------------------------------------------------------------

struct Irmaos {
    amb: Amb,
    item: &'static str,
    /// Texto do nome do sub-item escolhido.
    escolhido: &'static str,
    /// O que precisa sumir ao limpar o escolhido.
    sai: PathBuf,
    /// O que precisa continuar igual.
    ficam: Vec<PathBuf>,
    lixeira: bool,
}

fn irmaos_downloads() -> Irmaos {
    let amb = Amb::novo(Arvore::nova(), Falso::novo());
    amb.arv.arquivo("usuario/Downloads/dl_a.bin", 1_000);
    let sai = amb.arv.arquivo("usuario/Downloads/dl_b.bin", 2_000);
    amb.arv.arquivo("usuario/Downloads/dl_c.bin", 3_000);
    amb.arv.arquivo("usuario/Downloads/dl_d/dado.bin", 4_000);
    let ficam = vec![
        amb.arv.caminho("usuario/Downloads/dl_a.bin"),
        amb.arv.caminho("usuario/Downloads/dl_c.bin"),
        amb.arv.caminho("usuario/Downloads/dl_d"),
    ];
    Irmaos {
        amb,
        item: "downloads_antigos",
        escolhido: "dl_b",
        sai,
        ficam,
        lixeira: true,
    }
}

fn irmaos_restos() -> Irmaos {
    let amb = Amb::novo(Arvore::nova(), Falso::com_programas(programas_falsos()));
    amb.arv
        .arquivo("usuario/AppData/Roaming/ResAa/dados.bin", 2 * MIB);
    let sai = amb.arv.pasta("usuario/AppData/Roaming/ResBb");
    amb.arv
        .arquivo("usuario/AppData/Roaming/ResBb/dados.bin", 2 * MIB + 1);
    amb.arv
        .arquivo("usuario/AppData/Roaming/ResCc/dados.bin", 2 * MIB + 2);
    let ficam = vec![
        amb.arv.caminho("usuario/AppData/Roaming/ResAa"),
        amb.arv.caminho("usuario/AppData/Roaming/ResCc"),
    ];
    Irmaos {
        amb,
        item: "restos_programas",
        escolhido: "ResBb",
        sai,
        ficam,
        lixeira: true,
    }
}

fn irmaos_compilacao() -> Irmaos {
    let amb = Amb::novo(
        Arvore::nova(),
        Falso::com_git(Git::Lista(vec!["target".into()])),
    );
    for (nome, n) in [("pc_aa", 50_000), ("pc_bb", 51_000), ("pc_cc", 52_000)] {
        amb.arv
            .arquivo(&format!("usuario/Documents/{nome}/Cargo.toml"), 30);
        amb.arv
            .arquivo(&format!("usuario/Documents/{nome}/target/x.bin"), n);
    }
    let sai = amb.arv.caminho("usuario/Documents/pc_bb/target");
    let ficam = vec![
        amb.arv.caminho("usuario/Documents/pc_aa"),
        amb.arv.caminho("usuario/Documents/pc_cc"),
        amb.arv.caminho("usuario/Documents/pc_bb/Cargo.toml"),
    ];
    Irmaos {
        amb,
        item: "pastas_compilacao",
        escolhido: "pc_bb",
        sai,
        ficam,
        lixeira: false,
    }
}

fn irmaos_node_modules() -> Irmaos {
    let amb = Amb::novo(
        Arvore::nova(),
        Falso::com_git(Git::Lista(vec!["node_modules".into()])),
    );
    for nome in ["js_aa", "js_bb", "js_cc"] {
        projeto_js(&amb.arv, nome);
    }
    let sai = amb.arv.caminho("usuario/Documents/js_bb/node_modules");
    let ficam = vec![
        amb.arv.caminho("usuario/Documents/js_aa"),
        amb.arv.caminho("usuario/Documents/js_cc"),
        amb.arv.caminho("usuario/Documents/js_bb/package.json"),
    ];
    Irmaos {
        amb,
        item: "node_modules_parados",
        escolhido: "js_bb",
        sai,
        ficam,
        lixeira: false,
    }
}

#[test]
fn e20_so_o_sub_item_pedido_sai_nos_quatro_tipos() {
    for montar in [
        irmaos_downloads,
        irmaos_restos,
        irmaos_compilacao,
        irmaos_node_modules,
    ] {
        let g = montar();
        let a = g.amb.analisar();
        let item = achar(&a.itens, g.item).unwrap();
        assert!(item.sub_itens.len() >= 3, "{}", g.item);
        let fotos: Vec<u64> = g.ficam.iter().map(|p| foto(p)).collect();

        // O código do item pai sozinho não vale.
        assert_eq!(
            g.amb.recusada(&a, &[g.item]),
            CodigoErro::ItemTemSubItens,
            "{}",
            g.item
        );
        let codigo = sub(&a, g.item, g.escolhido);
        let r = g.amb.limpar(&a, &[&codigo]);
        assert_eq!(r.apagados.len(), 1, "{}: {r:?}", g.item);
        let ap = apagado(&r, &codigo).unwrap();
        assert_eq!(ap.item_pai, Some(CodigoItem(g.item.into())));
        assert!(!existe(&g.sai), "{}: o escolhido ficou", g.item);
        for (p, antes) in g.ficam.iter().zip(&fotos) {
            assert_eq!(foto(p), *antes, "{}: mexeu em {p:?}", g.item);
        }
        let chamadas = g.amb.lixeira.chamadas.lock().unwrap().len();
        assert_eq!(chamadas, usize::from(g.lixeira), "{}", g.item);
    }
}

// ---------------------------------------------------------------------------
// E22: o que nasce depois da análise não é apagado nem contado
// ---------------------------------------------------------------------------

#[test]
fn e22_arquivo_novo_depois_da_analise_nao_e_apagado_nem_contado() {
    let amb = amb_completo();
    let a = amb.analisar();
    std::thread::sleep(Duration::from_millis(60));
    let novo_temp = amb
        .arv
        .arquivo("usuario/AppData/Local/Temp/nasceu_depois.tmp", 999);
    let novo_dl = amb
        .arv
        .arquivo("usuario/Downloads/pasta_velha/nasceu_depois.bin", 55);
    let dl = sub(&a, "downloads_antigos", "pasta_velha");
    let r = amb.limpar(&a, &["temporarios_usuario", &dl]);

    assert!(existe(&novo_temp), "apagou o que nasceu depois");
    assert_eq!(r.bytes_liberados, 3_000, "contou o que nasceu depois");
    // A pasta que mudou fica inteira onde estava.
    assert!(existe(&novo_dl));
    assert!(existe(
        &amb.arv.caminho("usuario/Downloads/pasta_velha/dado.bin")
    ));
    assert!(pulado(&r, &dl, MotivoPulo::MudouDesdeAnalise));
    assert_eq!(r.bytes_enviados_lixeira, 0);
}

#[test]
fn e22_lixeira_que_mudou_depois_da_analise_nao_e_esvaziada() {
    let amb = amb_completo();
    let a = amb.analisar();
    std::thread::sleep(Duration::from_millis(60));
    let nova = amb
        .arv
        .arquivo("$Recycle.Bin/S-1-5-21/chegou_depois.bin", 77);
    let r = amb.limpar(&a, &["lixeira"]);
    assert!(pulado(&r, "lixeira", MotivoPulo::MudouDesdeAnalise));
    assert!(existe(&nova));
    assert!(existe(&amb.arv.caminho("$Recycle.Bin/S-1-5-21/lixo.bin")));
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
    assert_eq!(r.bytes_liberados, 0);
}

// ---------------------------------------------------------------------------
// E23: Lixeira e definitivo nunca são somados
// ---------------------------------------------------------------------------

#[test]
fn e23_bytes_da_lixeira_e_definitivos_ficam_separados_em_tudo() {
    let amb = amb_completo();
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    let codigos = [dl.as_str(), "temporarios_usuario", "cache_npm"];
    let previa = amb
        .motor
        .previa_limpeza(&PedidoPrevia {
            analise_id: a.analise_id.clone(),
            codigos: codigos.iter().map(|c| CodigoItem((*c).into())).collect(),
        })
        .unwrap();
    assert!(previa.invariantes_ok());
    assert_eq!(previa.bytes_para_lixeira, 7_000);
    assert_eq!(previa.bytes_definitivos, 6_000);
    assert_eq!(previa.bytes_total, 13_000);
    assert_eq!(previa.bytes_pulados, 0);
    assert!(previa.itens.iter().all(|i| i.sera_pulado.is_none()));

    let r = amb.limpar(&a, &codigos);
    assert_eq!(r.bytes_enviados_lixeira, 7_000);
    assert_eq!(r.bytes_liberados, 6_000);
    assert_eq!(r.bytes_anunciados, 13_000);
    // Lido de volta do arquivo do histórico.
    let volta = amb.historico.buscar(&r.limpeza_id).unwrap().unwrap();
    assert_eq!(volta.bytes_enviados_lixeira, 7_000);
    assert_eq!(volta.bytes_liberados, 6_000);
    assert!(volta.invariantes_ok());
    let p = amb
        .motor
        .historico(&PedidoHistorico {
            pagina: 1,
            por_pagina: Some(10),
        })
        .unwrap();
    assert_eq!(p.limpezas[0].bytes_enviados_lixeira, 7_000);
    assert_eq!(p.limpezas[0].bytes_liberados, 6_000);
}

#[test]
fn previa_mostra_o_que_sera_pulado_fora_do_total() {
    let amb = amb_completo();
    let a = amb.analisar();
    amb.sistema.abrir("chrome.exe");
    let p = amb
        .motor
        .previa_limpeza(&PedidoPrevia {
            analise_id: a.analise_id.clone(),
            codigos: vec![
                CodigoItem("cache_chrome".into()),
                CodigoItem("temporarios_usuario".into()),
            ],
        })
        .unwrap();
    assert!(p.invariantes_ok());
    assert_eq!(p.bytes_total, 3_000);
    assert_eq!(p.bytes_pulados, 4_100);
    let c = p
        .itens
        .iter()
        .find(|i| i.codigo.0 == "cache_chrome")
        .unwrap();
    assert_eq!(c.sera_pulado, Some(MotivoPulo::NavegadorAberto));
    // A prévia não apaga nada nem gasta a análise.
    assert!(existe(&amb.arv.caminho("usuario/AppData/Local/Temp/a.tmp")));
    amb.sistema.fechar_tudo();
    amb.limpar(&a, &["temporarios_usuario"]);
}

// ---------------------------------------------------------------------------
// E25: a Lixeira é esvaziada antes de qualquer envio
// ---------------------------------------------------------------------------

#[test]
fn e25_lixeira_esvaziada_antes_de_enviar_em_qualquer_ordem() {
    for ordem in [0, 1] {
        let amb = amb_completo();
        let a = amb.analisar();
        let dl = sub(&a, "downloads_antigos", "instalador_velho");
        let codigos: Vec<&str> = if ordem == 0 {
            vec!["lixeira", &dl]
        } else {
            vec![&dl, "lixeira"]
        };
        let r = amb.limpar(&a, &codigos);
        assert_eq!(
            *amb.lixeira.chamadas.lock().unwrap(),
            ["esvaziar", "enviar"],
            "ordem {ordem}"
        );
        assert!(!existe(&amb.arv.caminho("$Recycle.Bin/S-1-5-21/lixo.bin")));
        let guardados = na_lixeira(&amb.arv);
        assert_eq!(
            guardados.len(),
            1,
            "o download enviado precisa ficar recuperável"
        );
        assert!(guardados[0].contains("instalador_velho"));
        assert!(!existe(
            &amb.arv.caminho("usuario/Downloads/instalador_velho.exe")
        ));
        assert_eq!(r.bytes_liberados, 6_000);
        assert_eq!(r.bytes_enviados_lixeira, 7_000);
        assert!(apagado(&r, "lixeira").is_some());
    }
}

#[test]
fn e25_esvaziar_que_falha_nao_tenta_de_novo_e_nao_apaga_o_conteudo() {
    let amb = amb_completo();
    let a = amb.analisar();
    amb.lixeira.recusar_esvaziar.store(true, Ordering::Relaxed);
    let r = amb.limpar(&a, &["lixeira"]);
    assert_eq!(
        amb.lixeira
            .chamadas
            .lock()
            .unwrap()
            .iter()
            .filter(|c| **c == "esvaziar")
            .count(),
        1
    );
    assert!(r.erros.iter().any(|e| e.codigo.0 == "lixeira"));
    assert!(existe(&amb.arv.caminho("$Recycle.Bin/S-1-5-21/lixo.bin")));
    assert_eq!(r.bytes_liberados, 0);
    assert_eq!(r.bytes_nao_apagados, 6_000);
}

// ---------------------------------------------------------------------------
// Prova: o código que apaga recusa qualquer caminho fora da raiz de teste
// ---------------------------------------------------------------------------

#[test]
fn prova_apagador_recusa_caminho_fora_da_raiz_de_teste() {
    let dentro = Arvore::nova();
    let fora = Arvore::nova();
    let alheio = fora.arquivo("usuario/AppData/Local/Temp/alheio.tmp", 10);
    fora.arquivo("outro/x.bin", 5);
    let proprio = dentro.arquivo("usuario/AppData/Local/Temp/meu.tmp", 10);
    let limites = Limites::de(&dentro.raizes());

    assert!(!limites.arquivo_permitido(&alheio));
    assert!(!limites.raiz_permitida(fora.raiz()));
    assert!(!limites.raiz_permitida(&fora.caminho("usuario/AppData/Local/Temp")));
    // Caminho relativo ou com ".." nunca vale, mesmo "começando" dentro.
    let truque = dentro
        .caminho("usuario")
        .join("..")
        .join("..")
        .join("fora.tmp");
    assert!(!limites.arquivo_permitido(&truque));
    assert!(!limites.arquivo_permitido(Path::new("meu.tmp")));
    // A própria pasta do usuário nunca é apagada.
    assert!(!limites.arquivo_permitido(&dentro.caminho("usuario")));
    assert!(limites.arquivo_permitido(&proprio));

    let antes = hash_arvore(fora.raiz());
    let parado = AtomicBool::new(false);
    let ap = Apagador {
        limites: &limites,
        agora: futuro(),
        corte: SystemTime::now() + DIA,
        cancelar: &parado,
    };
    let mut ac = Acum::default();
    ap.pasta(
        &fora.caminho("usuario/AppData/Local/Temp"),
        true,
        None,
        &mut ac,
        0,
    );
    ap.pasta(fora.raiz(), false, None, &mut ac, 0);
    assert_eq!(
        hash_arvore(fora.raiz()),
        antes,
        "apagou fora da raiz de teste"
    );
    assert_eq!(ac.apagados, 0);
    assert!(ac.pulos.iter().all(|p| p.0 == MotivoPulo::AtalhoParaFora));
    assert!(existe(&alheio));

    // Dentro da raiz ele apaga normalmente.
    let mut ac = Acum::default();
    ap.pasta(
        &dentro.caminho("usuario/AppData/Local/Temp"),
        true,
        None,
        &mut ac,
        0,
    );
    assert_eq!(ac.apagados, 1);
    assert!(!existe(&proprio));
}

#[test]
fn prova_motor_recusa_alvo_adulterado_fora_da_raiz_de_teste() {
    let amb = amb_completo();
    let fora = Arvore::nova();
    fora.arquivo("usuario/AppData/Local/Temp/alheio.tmp", 10);
    fora.arquivo("usuario/Downloads/alheio_dl.bin", 20);
    let a = amb.analisar();
    let dl = sub(&a, "downloads_antigos", "instalador_velho");
    // Adultera o que o motor guardou: aponta os alvos para fora da raiz.
    {
        let mut estado = amb.motor.interno.estado.lock().unwrap();
        let Some(Registro::Concluida { verifs, .. }) = estado.registro_mut(&a.analise_id) else {
            panic!("análise não guardada");
        };
        for verif in verifs.values_mut() {
            for alvo in &mut verif.alvos {
                if alvo.codigo == "temporarios_usuario" {
                    alvo.caminhos = vec![fora.caminho("usuario/AppData/Local/Temp")];
                }
                if alvo.codigo == dl {
                    alvo.caminhos = vec![fora.caminho("usuario/Downloads/alheio_dl.bin")];
                }
            }
        }
    }
    let antes = hash_arvore(fora.raiz());
    let r = amb.limpar(&a, &["temporarios_usuario", &dl]);
    assert_eq!(
        hash_arvore(fora.raiz()),
        antes,
        "apagou fora da raiz de teste"
    );
    assert!(pulado(
        &r,
        "temporarios_usuario",
        MotivoPulo::AtalhoParaFora
    ));
    assert!(pulado(&r, &dl, MotivoPulo::AtalhoParaFora));
    assert_eq!(r.bytes_liberados + r.bytes_enviados_lixeira, 0);
    assert!(amb.lixeira.chamadas.lock().unwrap().is_empty());
}

/// A pasta que está sendo limpa fica presa: não dá para trocá-la no meio.
#[test]
fn pasta_nao_e_trocada_no_meio_da_limpeza() {
    let dentro = Arvore::nova();
    let fora = Arvore::nova();
    let pasta = "usuario/AppData/Local/Temp";
    dentro.arquivo("usuario/AppData/Local/Temp/grupo/item.tmp", 10);
    let alheio = fora.arquivo("outro/item.tmp", 10);
    let limites = Limites::de(&dentro.raizes());
    let parado = AtomicBool::new(false);
    let ap = Apagador {
        limites: &limites,
        agora: futuro(),
        corte: SystemTime::now() + DIA,
        cancelar: &parado,
    };

    let grupo = dentro.caminho("usuario/AppData/Local/Temp/grupo");
    let guardado = dentro.caminho("usuario/guardado");
    let destino = fora.caminho("outro");
    let trocou = std::rc::Rc::new(std::cell::Cell::new(false));
    let (alvo, t) = (grupo.clone(), trocou.clone());
    GANCHO.set(Some(Box::new(move |dir: &Path| {
        if dir.ends_with("grupo") && std::fs::rename(&alvo, &guardado).is_ok() {
            t.set(criar_junction(&alvo, &destino));
        }
    })));
    let mut ac = Acum::default();
    ap.pasta(&dentro.caminho(pasta), true, None, &mut ac, 0);
    GANCHO.set(None);

    assert!(existe(&alheio), "apagou fora da pasta");
    assert!(!trocou.get());
    assert_eq!(ac.apagados, 1);
    assert!(!existe(&grupo));
}

#[test]
fn so_limpa_o_que_a_ultima_previa_mostrou() {
    let dentro = Arvore::nova();
    dentro.arquivo("usuario/AppData/Local/Temp/a.tmp", 100);
    dentro.arquivo("usuario/AppData/Local/npm-cache/_cacache/b", 50);
    let amb = Amb::novo(dentro, Falso::novo());
    let a = amb.analisar();
    let outra = amb.analisar();
    let previa = |analise: &Analise, codigos: &[&str]| {
        let codigos = codigos.iter().map(|c| CodigoItem((*c).into())).collect();
        amb.motor
            .previa_limpeza(&PedidoPrevia {
                analise_id: analise.analise_id.clone(),
                codigos,
            })
            .unwrap()
    };
    let recusa = |p: &PedidoLimpeza| {
        let r = amb.motor.limpar(p, Arc::new(ColetorL::default()));
        assert_eq!(r.unwrap_err().codigo, CodigoErro::PreviaInvalida, "{p:?}");
        assert!(existe(&amb.arv.caminho("usuario/AppData/Local/Temp/a.tmp")));
    };
    let dois = ["temporarios_usuario", "cache_npm"];

    // Sem prévia, e com código inventado.
    let mut p = pedido(&a, &dois);
    recusa(&p);
    p.previa_id = IdOperacao("inventado".into());
    recusa(&p);
    // De outra análise.
    p.previa_id = previa(&outra, &dois).previa_id;
    recusa(&p);
    // Uma prévia nova invalida a anterior.
    let velha = previa(&a, &dois);
    let nova = previa(&a, &dois);
    assert_ne!(velha.previa_id, nova.previa_id);
    p.previa_id = velha.previa_id;
    recusa(&p);
    // Itens que não são os da prévia: menos, repetidos.
    for codigos in [
        &["temporarios_usuario"][..],
        &["temporarios_usuario", "cache_npm", "cache_npm"][..],
    ] {
        let mut errado = pedido(&a, codigos);
        errado.previa_id = nova.previa_id.clone();
        recusa(&errado);
    }
    // Nada disso gastou a análise nem a prévia; a ordem dos códigos não importa.
    let mut certo = pedido(&a, &["cache_npm", "temporarios_usuario"]);
    certo.previa_id = nova.previa_id;
    let c = Arc::new(ColetorL::default());
    amb.motor.limpar(&certo, c.clone()).unwrap();
    c.esperar_final();
    // Vale uma vez.
    let r = amb.motor.limpar(&certo, Arc::new(ColetorL::default()));
    assert_eq!(r.unwrap_err().codigo, CodigoErro::AnaliseJaUsada);
}
