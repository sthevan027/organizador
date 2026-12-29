//! Testes do aviso semanal. Tudo em pastas temporárias; o Agendador e a
//! notificação são dublês. O Agendador de verdade só roda na CI (windows.rs).

use super::*;
use crate::analise::sistema::Programa;
use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration as Dur;

const MIB: u64 = 1024 * 1024;

fn config(ligado: bool) -> ConfigAvisoSemanal {
    ConfigAvisoSemanal {
        ligado,
        dia: DiaSemana::Sexta,
        hora: 18,
        minuto: 30,
    }
}

fn ano_novo(h: u32, m: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2027, 1, 1)
        .unwrap()
        .and_hms_opt(h, m, 0)
        .unwrap()
}

fn data(d: u32, h: u32, m: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 12, d)
        .unwrap()
        .and_hms_opt(h, m, 0)
        .unwrap()
}

// ---------------------------------------------------------------------------
// Argumentos e horário
// ---------------------------------------------------------------------------

#[test]
fn argumentos_escolhem_o_modo() {
    assert_eq!(modo_dos_argumentos::<&str>(&[]), Modo::Janela);
    assert_eq!(modo_dos_argumentos(&["--aviso-semanal"]), Modo::SoAnalisar);
    assert_eq!(
        modo_dos_argumentos(&["--remover-aviso"]),
        Modo::RemoverAviso
    );
    // Remover vence: o desinstalador nunca pode cair em "analisar".
    assert_eq!(
        modo_dos_argumentos(&["--aviso-semanal", "--remover-aviso"]),
        Modo::RemoverAviso
    );
    // Clicar na notificação abre a janela normal, só marcada para a análise.
    assert_eq!(modo_dos_argumentos(&["--abrir-analise"]), Modo::Janela);
    assert_eq!(
        modo_dos_argumentos(&["--remover-aviso", "--apagar-dados"]),
        Modo::RemoverAvisoEDados
    );
    assert_eq!(modo_dos_argumentos(&["--apagar-dados"]), Modo::Janela);
    assert_eq!(
        modo_dos_argumentos(&["--aviso-semanal", "--apagar-dados"]),
        Modo::SoAnalisar
    );
    assert!(abriu_pelo_aviso(&[
        "--abrir-analise",
        "varrebit-aviso://analise"
    ]));
    assert!(!abriu_pelo_aviso(&["--aviso-semanal"]));
}

#[test]
fn proxima_execucao_e_sempre_depois_de_agora() {
    // 22/12/2026 é terça-feira.
    let sexta = config(true);
    assert_eq!(
        proxima_local(&sexta, data(22, 12, 0)),
        Some(data(25, 18, 30))
    );
    // No próprio dia, antes da hora: hoje. Na hora exata ou depois: semana que vem.
    assert_eq!(
        proxima_local(&sexta, data(25, 18, 29)),
        Some(data(25, 18, 30))
    );
    assert_eq!(
        proxima_local(&sexta, data(25, 18, 30)),
        Some(ano_novo(18, 30))
    );
    assert_eq!(
        proxima_local(&sexta, data(26, 9, 0)),
        Some(ano_novo(18, 30))
    );
    let mut seg = config(true);
    seg.dia = DiaSemana::Segunda;
    assert_eq!(proxima_local(&seg, data(22, 12, 0)), Some(data(28, 18, 30)));
    // Hora inválida não vira horário.
    let mut ruim = config(true);
    ruim.hora = 24;
    assert_eq!(proxima_local(&ruim, data(22, 12, 0)), None);
}

#[test]
fn tamanho_em_texto_curto() {
    assert_eq!(formatar_tamanho(5_583_457_484), "5,2 GB");
    assert_eq!(formatar_tamanho(340 * MIB), "340 MB");
    assert_eq!(formatar_tamanho(10), "1 MB");
}

// ---------------------------------------------------------------------------
// O serviço dos comandos
// ---------------------------------------------------------------------------

fn servico() -> (tempfile::TempDir, Arc<AgendadorEmMemoria>, Servico) {
    let pasta = tempfile::tempdir().unwrap();
    let ag = Arc::new(AgendadorEmMemoria::default());
    let s = Servico::novo(Armazem::novo(pasta.path().to_path_buf()), ag.clone());
    (pasta, ag, s)
}

#[test]
fn comeca_desligado_e_sem_agendamento() {
    let (_p, ag, s) = servico();
    let e = s.estado();
    assert!(!e.config.ligado);
    assert!(!e.agendamento_ativo);
    assert_eq!(e.proxima_execucao, None);
    assert_eq!(e.ultimo_resultado, None);
    assert!(!ag.existe());
}

#[test]
fn ligar_cria_o_agendamento_e_guarda_a_configuracao() {
    let (pasta, ag, s) = servico();
    let e = s.aplicar(config(true)).unwrap();
    assert!(e.config.ligado);
    assert!(e.agendamento_ativo);
    assert!(e.proxima_execucao.unwrap() > Utc::now());
    assert_eq!(ag.tarefa.lock().unwrap().as_ref().unwrap().hora, 18);
    // Outro serviço (app reaberto) lê o mesmo estado.
    let outro = Servico::novo(Armazem::novo(pasta.path().to_path_buf()), ag.clone());
    assert_eq!(outro.estado().config, config(true));
    assert!(outro.estado().agendamento_ativo);
}

#[test]
fn mudar_dia_e_hora_atualiza_a_mesma_tarefa() {
    let (_p, ag, s) = servico();
    s.aplicar(config(true)).unwrap();
    let mut nova = config(true);
    nova.dia = DiaSemana::Domingo;
    nova.hora = 7;
    let e = s.aplicar(nova.clone()).unwrap();
    assert_eq!(e.config, nova);
    assert_eq!(ag.tarefa.lock().unwrap().as_ref(), Some(&nova));
}

#[test]
fn desligar_remove_o_agendamento() {
    let (_p, ag, s) = servico();
    s.aplicar(config(true)).unwrap();
    let e = s.aplicar(config(false)).unwrap();
    assert!(!e.config.ligado);
    assert!(!e.agendamento_ativo);
    assert_eq!(e.proxima_execucao, None);
    assert!(!ag.existe());
}

#[test]
fn windows_recusando_vira_agendamento_falhou_e_nada_muda() {
    let (_p, ag, s) = servico();
    ag.recusa.store(true, Ordering::Relaxed);
    let erro = s.aplicar(config(true)).unwrap_err();
    assert_eq!(erro.codigo, CodigoErro::AgendamentoFalhou);
    assert!(
        !s.estado().config.ligado,
        "a configuração não pode ficar ligada sem tarefa"
    );
    // Desligar também avisa se o Windows recusar remover.
    ag.recusa.store(false, Ordering::Relaxed);
    s.aplicar(config(true)).unwrap();
    ag.recusa.store(true, Ordering::Relaxed);
    let erro = s.aplicar(config(false)).unwrap_err();
    assert_eq!(erro.codigo, CodigoErro::AgendamentoFalhou);
    assert!(s.estado().config.ligado);
}

#[test]
fn configuracao_invalida_nem_chega_ao_agendador() {
    let (_p, ag, s) = servico();
    let mut c = config(true);
    c.hora = 25;
    assert_eq!(
        s.aplicar(c).unwrap_err().codigo,
        CodigoErro::ConfiguracaoInvalida
    );
    assert!(!ag.existe());
}

#[test]
fn ligado_sem_tarefa_aparece_como_agendamento_inativo() {
    let (_p, ag, s) = servico();
    s.aplicar(config(true)).unwrap();
    // Alguém apagou a tarefa por fora.
    *ag.tarefa.lock().unwrap() = None;
    let e = s.estado();
    assert!(e.config.ligado);
    assert!(!e.agendamento_ativo);
    assert_eq!(e.proxima_execucao, None);
}

#[test]
fn modo_remover_aviso_tira_a_tarefa_e_desliga() {
    let (pasta, ag, s) = servico();
    s.aplicar(config(true)).unwrap();
    let armazem = Armazem::novo(pasta.path().to_path_buf());
    assert_eq!(remover_aviso(&armazem, ag.as_ref()), 0);
    assert!(!ag.existe());
    assert!(!s.estado().config.ligado);
    // Repetir é inofensivo.
    assert_eq!(remover_aviso(&armazem, ag.as_ref()), 0);
}

#[test]
fn modo_remover_aviso_nao_cria_arquivo_nenhum() {
    let pasta = tempfile::tempdir().unwrap();
    let ag = AgendadorEmMemoria::default();
    let armazem = Armazem::novo(pasta.path().join("Varrebit"));
    assert_eq!(remover_aviso(&armazem, &ag), 0);
    assert!(!pasta.path().join("Varrebit").exists());
}

#[test]
fn modo_remover_aviso_falha_se_o_windows_recusar() {
    let pasta = tempfile::tempdir().unwrap();
    let ag = AgendadorEmMemoria::default();
    ag.recusa.store(true, Ordering::Relaxed);
    assert_eq!(
        remover_aviso(&Armazem::novo(pasta.path().to_path_buf()), &ag),
        1
    );
}

// ---------------------------------------------------------------------------
// O modo "só analisar"
// ---------------------------------------------------------------------------

struct SistemaVazio;

impl Sistema for SistemaVazio {
    fn processos(&self) -> Option<Vec<String>> {
        Some(Vec::new())
    }
    fn caminhos_de_processos(&self) -> Option<Vec<PathBuf>> {
        Some(Vec::new())
    }
    fn programas(&self) -> (Vec<Programa>, bool) {
        (Vec::new(), true)
    }
    fn git_ignora(&self, _: &Path, _: &str) -> bool {
        false
    }
    fn git_versionados(&self, _: &Path, _: &str) -> Option<bool> {
        Some(false)
    }
    fn pastas_do_path(&self) -> Option<Vec<PathBuf>> {
        Some(Vec::new())
    }
}

#[derive(Default)]
struct NotificadorFalso {
    avisos: Mutex<Vec<u64>>,
}

impl Notificador for NotificadorFalso {
    fn avisar(&self, bytes: u64) -> Result<(), Falhou> {
        self.avisos.lock().unwrap().push(bytes);
        Ok(())
    }
}

/// Todos os arquivos (caminho -> tamanho) de uma pasta.
fn foto(raiz: &Path) -> BTreeMap<PathBuf, u64> {
    fn andar(p: &Path, f: &mut BTreeMap<PathBuf, u64>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            let m = e.metadata().unwrap();
            if m.is_dir() {
                f.insert(e.path(), 0);
                andar(&e.path(), f);
            } else {
                f.insert(e.path(), m.len());
            }
        }
    }
    let mut f = BTreeMap::new();
    andar(raiz, &mut f);
    f
}

struct Cenario {
    raiz: tempfile::TempDir,
    raizes: Raizes,
    armazem_pasta: tempfile::TempDir,
    armazem: Armazem,
}

impl Cenario {
    fn novo(ligado: bool, tamanho_do_temporario: usize) -> Self {
        let raiz = tempfile::tempdir().unwrap();
        let raizes = Raizes::de_teste(raiz.path()).unwrap();
        let temp = raizes.temp_usuario();
        fs::create_dir_all(&temp).unwrap();
        fs::write(temp.join("velho.tmp"), vec![7u8; tamanho_do_temporario]).unwrap();
        let armazem_pasta = tempfile::tempdir().unwrap();
        let armazem = Armazem::novo(armazem_pasta.path().to_path_buf());
        if ligado {
            armazem.mudar(|g| g.config = config(true)).unwrap();
        }
        Self {
            raiz,
            raizes,
            armazem_pasta,
            armazem,
        }
    }

    /// 30 dias depois: o temporário já passou dos 7 dias.
    fn rodar(&self, n: &NotificadorFalso, minimo: u64) -> EstadoOperacao {
        let agora = SystemTime::now() + Dur::from_secs(30 * 86_400);
        rodar_so_analisar(&self.raizes, &SistemaVazio, agora, &self.armazem, n, minimo)
    }
}

#[test]
fn so_analisar_avisa_com_o_total_grava_o_resultado_e_nao_mexe_em_nada() {
    let c = Cenario::novo(true, 3 * MIB as usize);
    let antes = foto(c.raiz.path());
    let n = NotificadorFalso::default();
    assert_eq!(c.rodar(&n, MIB), EstadoOperacao::Concluida);

    let avisos = n.avisos.lock().unwrap().clone();
    assert_eq!(avisos.len(), 1, "devia avisar uma vez");
    assert!(avisos[0] >= 3 * MIB, "total do aviso: {}", avisos[0]);
    let ultimo = c.armazem.ler().ultimo_resultado.unwrap();
    assert_eq!(ultimo.estado, EstadoOperacao::Concluida);
    assert_eq!(ultimo.bytes_encontrados, avisos[0]);
    // O disco ficou exatamente como estava.
    assert_eq!(foto(c.raiz.path()), antes);
    assert!(c.raizes.temp_usuario().join("velho.tmp").is_file());
}

#[test]
fn so_analisar_sem_o_que_revisar_nao_avisa_mas_grava() {
    let c = Cenario::novo(true, 10);
    let n = NotificadorFalso::default();
    assert_eq!(c.rodar(&n, MIB), EstadoOperacao::Concluida);
    assert!(n.avisos.lock().unwrap().is_empty());
    let ultimo = c.armazem.ler().ultimo_resultado.unwrap();
    assert!(ultimo.bytes_encontrados < MIB);
}

#[test]
fn so_analisar_com_o_aviso_desligado_nao_faz_nada() {
    let c = Cenario::novo(false, 3 * MIB as usize);
    let n = NotificadorFalso::default();
    assert_eq!(c.rodar(&n, MIB), EstadoOperacao::Cancelada);
    assert!(n.avisos.lock().unwrap().is_empty());
    assert!(c.armazem.ler().ultimo_resultado.is_none());
    assert!(!c.armazem_pasta.path().join("aviso.json").exists());
}

/// O módulo do aviso não importa nem cita nada que apague. Quem lê o código
/// acima da seção de testes não acha caminho de limpeza: só `analisar`.
#[test]
fn o_codigo_do_aviso_nao_chega_a_nenhum_caminho_de_limpeza() {
    let fontes = [
        ("mod.rs", include_str!("mod.rs")),
        ("windows.rs", include_str!("windows.rs")),
    ];
    let proibidos = [
        "analise::limpeza",
        "analise::lixeira",
        "LixeiraReal",
        "AdminIndisponivel",
        "Motor",
        ".enviar(",
        "esvaziar",
        "remove_dir",
        "fs::copy",
    ];
    for (nome, fonte) in fontes {
        let fonte = fonte.replace("\r\n", "\n");
        let codigo = fonte.split("#[cfg(test)]\nmod testes").next().unwrap();
        for p in proibidos {
            assert!(
                !codigo.contains(p),
                "{nome}: o código do aviso não pode citar `{p}`"
            );
        }
        let remove_files = codigo.matches("remove_file").count();
        let permitido = usize::from(nome == "windows.rs");
        assert_eq!(
            remove_files, permitido,
            "{nome}: só o XML provisório da tarefa pode ser apagado"
        );
    }
}

// ---------------------------------------------------------------------------
// Instância única e gravação atômica
// ---------------------------------------------------------------------------

#[test]
fn so_o_argumento_exato_abre_a_analise_e_o_resto_e_ignorado() {
    assert!(abriu_pelo_aviso(&["--abrir-analise"]));
    for outro in [
        "--abrir-analise=tudo",
        "--abrir-confirmacao",
        "--limpar",
        "--ABRIR-ANALISE",
        "abrir-analise",
        "",
    ] {
        assert!(!abriu_pelo_aviso(&[outro]), "{outro:?} não deveria contar");
    }
    assert!(!abriu_pelo_aviso::<&str>(&[]));
}

#[test]
fn a_segunda_abertura_sai_do_plugin_antes_de_criar_o_motor() {
    // A segunda instância repassa os argumentos e sai dentro do plugin, que roda
    // antes do `setup`. O Motor só pode nascer dentro do `setup`, e o plugin tem
    // de ser o primeiro da lista.
    let lib = include_str!("../lib.rs").replace("\r\n", "\n");
    let plugin = lib
        .find("tauri_plugin_single_instance::init")
        .expect("falta o plugin de instância única");
    let setup = lib.find(".setup(").expect("falta o setup");
    let motor = lib.find("Motor::novo(raizes").expect("falta o Motor");
    assert!(
        plugin < setup && setup < motor,
        "o Motor precisa nascer no setup"
    );
    assert_eq!(lib.matches("Motor::novo(").count(), 1);
    assert!(
        lib.find(".plugin(").unwrap() < lib.find(".setup(").unwrap(),
        "o plugin vem primeiro"
    );
}

#[test]
fn os_arquivos_gravados_usam_provisorio_unico_e_renomeiam() {
    let aviso = include_str!("mod.rs").replace("\r\n", "\n");
    let historico = include_str!("../analise/historico.rs").replace("\r\n", "\n");
    for (nome, texto) in [("aviso", aviso), ("historico", historico)] {
        assert!(
            texto.contains("std::process::id()"),
            "{nome}: o arquivo provisório precisa ser único por processo"
        );
        assert!(
            texto.contains("fs::rename(&provisorio"),
            "{nome}: sem rename"
        );
    }
}

#[test]
fn duas_gravacoes_ao_mesmo_tempo_nao_corrompem_nem_deixam_provisorio() {
    let pasta = tempfile::tempdir().unwrap();
    // Um `Armazem` só para as duas linhas, como no app (um por processo).
    let a = Armazem::novo(pasta.path().to_path_buf());
    std::thread::scope(|s| {
        s.spawn(|| {
            for h in 0..40u8 {
                let _ = a.mudar(|g| g.config.hora = h % 24);
            }
        });
        s.spawn(|| {
            for m in 0..40u8 {
                let _ = a.mudar(|g| g.config.minuto = m % 60);
            }
        });
    });
    // O arquivo continua legível e é um JSON inteiro.
    let texto = std::fs::read_to_string(pasta.path().join("aviso.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&texto).expect("aviso.json corrompido");
    let sobras: Vec<_> = std::fs::read_dir(pasta.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(sobras.is_empty(), "sobrou provisório: {sobras:?}");
}

#[test]
fn duas_mudancas_ao_mesmo_tempo_ficam_as_duas() {
    let pasta = tempfile::tempdir().unwrap();
    let a = Armazem::novo(pasta.path().to_path_buf());
    let (li, leu) = std::sync::mpsc::channel();
    let (fim, terminou) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        let a = &a;
        s.spawn(move || {
            a.mudar(|g| {
                li.send(()).unwrap();
                // Dá tempo para a outra linha tentar mudar no meio.
                let _ = terminou.recv_timeout(Dur::from_millis(300));
                g.config.hora = 7;
            })
            .unwrap();
        });
        s.spawn(move || {
            leu.recv().unwrap();
            a.mudar(|g| g.config.minuto = 45).unwrap();
            let _ = fim.send(());
        });
    });
    let g = a.ler();
    assert_eq!((g.config.hora, g.config.minuto), (7, 45));
}

// ---------------------------------------------------------------------------
// Criar o aviso sem deixar sobra (ressalva A da tarefa 7)
// ---------------------------------------------------------------------------

/// Passos de mentira: registram o que foi feito e falham onde o teste mandar.
#[derive(Default)]
struct PassosDeTeste {
    tarefa: std::cell::Cell<bool>,
    chaves: std::cell::Cell<bool>,
    falha_chaves: bool,
    falha_tarefa: bool,
}

impl PassosDoAgendamento for PassosDeTeste {
    fn tarefa_existe(&self) -> bool {
        self.tarefa.get()
    }
    fn gravar_tarefa(&self) -> Result<(), Falhou> {
        if self.falha_tarefa {
            return Err(Falhou);
        }
        self.tarefa.set(true);
        Ok(())
    }
    fn registrar_notificacao(&self) -> Result<(), Falhou> {
        self.chaves.set(true);
        if self.falha_chaves {
            Err(Falhou)
        } else {
            Ok(())
        }
    }
    fn esquecer_notificacao(&self) -> Result<(), Falhou> {
        self.chaves.set(false);
        Ok(())
    }
}

#[test]
fn criar_com_tudo_certo_deixa_tarefa_e_chaves() {
    let p = PassosDeTeste::default();
    assert_eq!(criar_com_desfazer(&p), Ok(()));
    assert!(p.tarefa.get() && p.chaves.get());
}

#[test]
fn chaves_falham_nao_deixa_tarefa_orfa_nem_chaves_pela_metade() {
    let p = PassosDeTeste {
        falha_chaves: true,
        ..Default::default()
    };
    assert_eq!(criar_com_desfazer(&p), Err(Falhou));
    assert!(!p.tarefa.get(), "a tarefa não pode ficar órfã");
    assert!(!p.chaves.get(), "as chaves pela metade foram desfeitas");
}

#[test]
fn tarefa_falha_depois_das_chaves_desfaz_as_chaves_novas() {
    let p = PassosDeTeste {
        falha_tarefa: true,
        ..Default::default()
    };
    assert_eq!(criar_com_desfazer(&p), Err(Falhou));
    assert!(!p.tarefa.get());
    assert!(!p.chaves.get());
}

#[test]
fn atualizar_com_falha_mantem_a_tarefa_e_as_chaves_de_antes() {
    let p = PassosDeTeste {
        falha_chaves: true,
        ..Default::default()
    };
    p.tarefa.set(true);
    assert_eq!(criar_com_desfazer(&p), Err(Falhou));
    assert!(p.tarefa.get(), "a tarefa anterior continua como estava");
}

#[test]
fn servico_com_falha_devolve_agendamento_falhou_e_guarda_a_config_antiga() {
    // O serviço só grava a configuração depois que o agendador deu certo.
    let pasta = tempfile::tempdir().unwrap();
    let ag = Arc::new(AgendadorEmMemoria::default());
    ag.recusa.store(true, Ordering::Relaxed);
    let s = Servico::novo(Armazem::novo(pasta.path().to_path_buf()), ag);
    let e = s.aplicar(config(true)).unwrap_err();
    assert_eq!(e.codigo, CodigoErro::AgendamentoFalhou);
    assert!(!s.estado().config.ligado, "a config antiga ficou");
}

#[cfg(windows)]
#[test]
fn sem_conseguir_ler_nao_grava_o_padrao_por_cima() {
    use std::os::windows::fs::OpenOptionsExt;
    let pasta = tempfile::tempdir().unwrap();
    let arquivo = pasta.path().join("aviso.json");
    let a = Armazem::novo(pasta.path().to_path_buf());
    a.mudar(|g| g.config.hora = 7).unwrap();
    let antes = std::fs::read(&arquivo).unwrap();
    // Só `FILE_SHARE_DELETE`: a leitura falha, mas trocar o arquivo ainda daria.
    let preso = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(4)
        .open(&arquivo)
        .unwrap();
    assert!(std::fs::read(&arquivo).is_err());
    assert_eq!(a.mudar(|g| g.config.minuto = 45), Err(Falhou));
    drop(preso);
    assert_eq!(std::fs::read(&arquivo).unwrap(), antes);
}

/// Grava uma configuração e prende o arquivo: a leitura falha, a troca não.
#[cfg(windows)]
fn prender_config(s: &Servico, pasta: &std::path::Path) -> (Vec<u8>, std::fs::File) {
    use std::os::windows::fs::OpenOptionsExt;
    s.aplicar(config(true)).unwrap();
    let arquivo = pasta.join("aviso.json");
    let antes = std::fs::read(&arquivo).unwrap();
    let preso = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(4)
        .open(&arquivo)
        .unwrap();
    (antes, preso)
}

#[cfg(windows)]
#[test]
fn arquivo_preso_que_solta_logo_e_lido_na_nova_tentativa() {
    let (pasta, _ag, s) = servico();
    let (_antes, preso) = prender_config(&s, pasta.path());
    let soltar = std::thread::spawn(move || {
        std::thread::sleep(Dur::from_millis(5));
        drop(preso);
    });
    let a = Armazem::novo(pasta.path().to_path_buf());
    assert_eq!(a.mudar(|g| g.config.hora = 7), Ok(()));
    soltar.join().unwrap();
    assert_eq!(a.ler().config.hora, 7);
    assert!(a.ler().config.ligado);
}

#[cfg(windows)]
#[test]
fn sem_conseguir_ler_o_servico_nao_mexe_na_tarefa() {
    let (pasta, ag, s) = servico();
    let (antes, preso) = prender_config(&s, pasta.path());
    for ligado in [false, true] {
        let mut nova = config(ligado);
        nova.hora = 7;
        assert_eq!(s.aplicar(nova).unwrap_err().codigo, CodigoErro::Interno);
        assert_eq!(*ag.tarefa.lock().unwrap(), Some(config(true)));
    }
    drop(preso);
    assert_eq!(
        std::fs::read(pasta.path().join("aviso.json")).unwrap(),
        antes
    );
}

#[cfg(windows)]
#[test]
fn sem_conseguir_ler_a_remocao_devolve_1_e_nao_grava() {
    let (pasta, ag, s) = servico();
    let (antes, preso) = prender_config(&s, pasta.path());
    let armazem = Armazem::novo(pasta.path().to_path_buf());
    assert_eq!(remover_aviso(&armazem, ag.as_ref()), 1);
    assert!(!ag.existe(), "a tarefa sai mesmo assim");
    drop(preso);
    assert_eq!(
        std::fs::read(pasta.path().join("aviso.json")).unwrap(),
        antes
    );
}

#[test]
fn conteudo_invalido_nao_impede_salvar() {
    let (pasta, _ag, s) = servico();
    std::fs::write(pasta.path().join("aviso.json"), "{ pela metade").unwrap();
    assert!(!s.estado().config.ligado);
    s.aplicar(config(true)).unwrap();
    assert_eq!(s.estado().config, config(true));
}
