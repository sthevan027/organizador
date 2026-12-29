//! Aviso semanal: o Agendador do Windows abre o app em modo "só analisar",
//! que mede o que há para revisar e mostra uma notificação. **Nunca apaga.**
//!
//! Este módulo não importa o motor de limpeza, a Lixeira nem o ajudante com
//! administrador: o modo "só analisar" só chama `analisar`, que apenas lê. Um
//! teste (`o_codigo_do_aviso_nao_chega_a_nenhum_caminho_de_limpeza`) trava isso.
//!
//! Regras do aviso:
//! - Sem administrador, tudo local, nada sai do computador.
//! - Só existe o agendamento enquanto o aviso está ligado. Desligar remove a
//!   tarefa; o desinstalador chama o app com `--remover-aviso`.
//! - Só avisa quando o que há para revisar passa de [`MINIMO_PARA_AVISAR`].
//!   Abaixo disso não há notificação (o resultado ainda fica gravado).

use crate::analise::analisar;
use crate::analise::raizes::Raizes;
use crate::analise::sistema::Sistema;
use crate::contrato::{
    validar_config_aviso, CodigoErro, ConfigAvisoSemanal, DiaSemana, ErroContrato,
    EstadoAvisoSemanal, EstadoOperacao, Grupo, UltimoAviso,
};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, TimeZone, Utc, Weekday};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

#[cfg(windows)]
pub mod windows;

/// Argumento que o Agendador passa: analisa, avisa e sai. Sem janela.
pub const ARG_SO_ANALISAR: &str = "--aviso-semanal";
/// Argumento para o desinstalador: remove o agendamento e sai. Sem janela.
pub const ARG_REMOVER_AVISO: &str = "--remover-aviso";
/// Junto de `--remover-aviso`: o desinstalador pede para apagar os dados do
/// usuário. Sozinho, não faz nada.
pub const ARG_APAGAR_DADOS: &str = "--apagar-dados";
/// Argumento de quando a pessoa clica na notificação: abre direto na análise.
pub const ARG_ABRIR_ANALISE: &str = "--abrir-analise";

/// Nome fixo da tarefa no Agendador do Windows.
pub const NOME_TAREFA: &str = "Varrebit - Aviso semanal";

/// Abaixo disto (100 MiB) não vale incomodar a pessoa com uma notificação.
pub const MINIMO_PARA_AVISAR: u64 = 100 * 1024 * 1024;

const NOME_ARQUIVO: &str = "aviso.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// App normal, com janela.
    Janela,
    /// Chamado pelo Agendador: só analisar e avisar.
    SoAnalisar,
    /// Chamado pelo desinstalador: tirar o agendamento.
    RemoverAviso,
    /// O mesmo, e depois apagar os dados do usuário atual.
    RemoverAvisoEDados,
}

/// Qual modo os argumentos da linha de comando pedem. Remover vence analisar.
pub fn modo_dos_argumentos<S: AsRef<str>>(args: &[S]) -> Modo {
    let tem = |nome: &str| args.iter().any(|a| a.as_ref() == nome);
    if tem(ARG_REMOVER_AVISO) {
        if tem(ARG_APAGAR_DADOS) {
            Modo::RemoverAvisoEDados
        } else {
            Modo::RemoverAviso
        }
    } else if tem(ARG_SO_ANALISAR) {
        Modo::SoAnalisar
    } else {
        Modo::Janela
    }
}

/// O app foi aberto clicando na notificação?
pub fn abriu_pelo_aviso<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == ARG_ABRIR_ANALISE)
}

// ---------------------------------------------------------------------------
// O que o aviso usa do Windows (atrás de traits, para os testes trocarem)
// ---------------------------------------------------------------------------

/// Uma operação do Windows não deu certo. Sem detalhes: o app só mostra o
/// código `agendamento_falhou`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Falhou;

/// O agendamento no Agendador de Tarefas do usuário atual.
pub trait Agendador: Send + Sync {
    /// Cria a tarefa, ou a atualiza se já existir.
    fn criar(&self, config: &ConfigAvisoSemanal) -> Result<(), Falhou>;
    /// Remove a tarefa e o que foi registrado para a notificação. Não é erro
    /// se ela já não existir.
    fn remover(&self) -> Result<(), Falhou>;
    /// A tarefa existe agora?
    fn existe(&self) -> bool;
}

/// Os passos de criar o aviso no Windows, separados para o desfazer ser testável.
pub trait PassosDoAgendamento {
    /// A tarefa já existe agora?
    fn tarefa_existe(&self) -> bool;
    /// Cria ou atualiza a tarefa. Se falhar, não deixa tarefa nova.
    fn gravar_tarefa(&self) -> Result<(), Falhou>;
    fn registrar_notificacao(&self) -> Result<(), Falhou>;
    fn esquecer_notificacao(&self) -> Result<(), Falhou>;
}

/// Cria o aviso sem deixar sobra se algo falhar. Primeiro a notificação (as
/// chaves do usuário, que são idempotentes), depois a tarefa. Assim, se a
/// notificação falhar, a tarefa nem é tocada e a anterior continua como estava;
/// se a tarefa falhar e não havia uma antes, as chaves recém-criadas são
/// desfeitas (nada fica órfão). Se havia uma tarefa antes, ela segue como estava.
pub fn criar_com_desfazer(passos: &dyn PassosDoAgendamento) -> Result<(), Falhou> {
    let existia = passos.tarefa_existe();
    if passos.registrar_notificacao().is_err() {
        if !existia {
            let _ = passos.esquecer_notificacao();
        }
        return Err(Falhou);
    }
    if passos.gravar_tarefa().is_err() {
        if !existia {
            let _ = passos.esquecer_notificacao();
        }
        return Err(Falhou);
    }
    Ok(())
}

pub trait Notificador: Send + Sync {
    /// Mostra "há X para revisar". Clicar abre o app na análise.
    fn avisar(&self, bytes: u64) -> Result<(), Falhou>;
}

// ---------------------------------------------------------------------------
// O que fica gravado (configuração e último resultado)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Guardado {
    config: ConfigAvisoSemanal,
    ultimo_resultado: Option<UltimoAviso>,
}

fn config_padrao() -> ConfigAvisoSemanal {
    ConfigAvisoSemanal {
        ligado: false,
        dia: DiaSemana::Sexta,
        hora: 18,
        minuto: 0,
    }
}

fn guardado_padrao() -> Guardado {
    Guardado {
        config: config_padrao(),
        ultimo_resultado: None,
    }
}

/// Arquivo `aviso.json` na pasta do app. Escrita atômica (arquivo provisório).
pub struct Armazem {
    pasta: PathBuf,
    escrita: Mutex<()>,
}

impl Armazem {
    pub fn novo(pasta: PathBuf) -> Self {
        Self {
            pasta,
            escrita: Mutex::new(()),
        }
    }

    /// Para mostrar: na dúvida, o padrão. Quem vai gravar usa `tentar_ler`.
    fn ler(&self) -> Guardado {
        self.tentar_ler().unwrap_or_else(|_| guardado_padrao())
    }

    /// `Err` só quando o arquivo existe (ou pode existir) e não deu para ler.
    /// Sem arquivo, ou com conteúdo que não se entende, vale o padrão.
    /// Outra falha costuma ser passageira (o arquivo está sendo trocado ou
    /// preso por um instante), então tenta mais duas vezes antes de desistir.
    fn tentar_ler(&self) -> Result<Guardado, Falhou> {
        let caminho = self.pasta.join(NOME_ARQUIVO);
        for tentativa in 1..=3 {
            match fs::read(&caminho) {
                Ok(b) => {
                    return Ok(serde_json::from_slice(&b).unwrap_or_else(|_| guardado_padrao()))
                }
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(guardado_padrao()),
                Err(_) if tentativa < 3 => std::thread::sleep(std::time::Duration::from_millis(20)),
                Err(_) => {}
            }
        }
        Err(Falhou)
    }

    fn existe(&self) -> bool {
        self.pasta.join(NOME_ARQUIVO).is_file()
    }

    /// Só `mudar` chama, já com a trava.
    fn gravar(&self, g: &Guardado) -> Result<(), Falhou> {
        fs::create_dir_all(&self.pasta).map_err(|_| Falhou)?;
        let texto = serde_json::to_vec(g).map_err(|_| Falhou)?;
        let provisorio = self
            .pasta
            .join(format!("aviso.json.{}.tmp", std::process::id()));
        fs::write(&provisorio, texto).map_err(|_| Falhou)?;
        fs::rename(&provisorio, self.pasta.join(NOME_ARQUIVO)).map_err(|_| Falhou)
    }

    fn mudar(&self, f: impl FnOnce(&mut Guardado)) -> Result<(), Falhou> {
        // Ler, mudar e gravar na mesma trava: duas mudanças não se atropelam.
        let _trava = self.escrita.lock().unwrap_or_else(|e| e.into_inner());
        // Sem ler o que está gravado, não grava o padrão por cima.
        let mut g = self.tentar_ler()?;
        f(&mut g);
        self.gravar(&g)
    }
}

// ---------------------------------------------------------------------------
// Quando roda a próxima vez
// ---------------------------------------------------------------------------

fn dia_do_chrono(d: DiaSemana) -> Weekday {
    match d {
        DiaSemana::Segunda => Weekday::Mon,
        DiaSemana::Terca => Weekday::Tue,
        DiaSemana::Quarta => Weekday::Wed,
        DiaSemana::Quinta => Weekday::Thu,
        DiaSemana::Sexta => Weekday::Fri,
        DiaSemana::Sabado => Weekday::Sat,
        DiaSemana::Domingo => Weekday::Sun,
    }
}

/// Próximo dia e hora (horário local do computador) estritamente depois de
/// `agora`. `None` só para configuração inválida.
pub fn proxima_local(config: &ConfigAvisoSemanal, agora: NaiveDateTime) -> Option<NaiveDateTime> {
    let alvo = dia_do_chrono(config.dia);
    let hoje = agora.date().weekday();
    let dias = (i64::from(alvo.num_days_from_monday()) - i64::from(hoje.num_days_from_monday()))
        .rem_euclid(7);
    let data = agora.date() + Duration::days(dias);
    let mut candidato = data.and_hms_opt(u32::from(config.hora), u32::from(config.minuto), 0)?;
    if candidato <= agora {
        candidato += Duration::days(7);
    }
    Some(candidato)
}

fn local_para_utc(l: NaiveDateTime) -> Option<DateTime<Utc>> {
    let t = Local.from_local_datetime(&l);
    t.earliest()
        .or_else(|| t.latest())
        .map(|d| d.with_timezone(&Utc))
}

// ---------------------------------------------------------------------------
// O serviço dos comandos `aviso_semanal` e `ler_aviso_semanal`
// ---------------------------------------------------------------------------

pub struct Servico {
    armazem: Armazem,
    agendador: Arc<dyn Agendador>,
}

impl Servico {
    pub fn novo(armazem: Armazem, agendador: Arc<dyn Agendador>) -> Self {
        Self { armazem, agendador }
    }

    /// Salva a configuração e cria, atualiza ou remove a tarefa. Se o Windows
    /// recusar, devolve `agendamento_falhou` e a configuração antiga fica.
    pub fn aplicar(&self, config: ConfigAvisoSemanal) -> Result<EstadoAvisoSemanal, ErroContrato> {
        validar_config_aviso(&config)?;
        // Ler antes: se não der, a tarefa nem é tocada e não fica diferente
        // do que está gravado.
        self.armazem
            .tentar_ler()
            .map_err(|_| ErroContrato::novo(CodigoErro::Interno))?;
        let feito = if config.ligado {
            self.agendador.criar(&config)
        } else {
            self.agendador.remover()
        };
        if feito.is_err() {
            return Err(ErroContrato::novo(CodigoErro::AgendamentoFalhou));
        }
        self.armazem
            .mudar(|g| g.config = config)
            .map_err(|_| ErroContrato::novo(CodigoErro::Interno))?;
        Ok(self.estado())
    }

    /// Só lê: configuração salva, se a tarefa existe de verdade e o último
    /// resultado.
    pub fn estado(&self) -> EstadoAvisoSemanal {
        let g = self.armazem.ler();
        let ativo = self.agendador.existe();
        let proxima = if g.config.ligado && ativo {
            proxima_local(&g.config, Local::now().naive_local()).and_then(local_para_utc)
        } else {
            None
        };
        EstadoAvisoSemanal {
            config: g.config,
            agendamento_ativo: ativo,
            proxima_execucao: proxima,
            ultimo_resultado: g.ultimo_resultado,
        }
    }
}

/// Modo `--remover-aviso` (desinstalador): tira a tarefa e marca o aviso como
/// desligado. Devolve o código de saída do processo.
pub fn remover_aviso(armazem: &Armazem, agendador: &dyn Agendador) -> i32 {
    let tarefa = agendador.remover();
    // Só mexe no arquivo se ele já existir: o desinstalador não cria nada.
    let arquivo = if armazem.existe() {
        armazem.mudar(|g| g.config.ligado = false)
    } else {
        Ok(())
    };
    if tarefa.is_ok() && arquivo.is_ok() {
        0
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// O modo "só analisar"
// ---------------------------------------------------------------------------

/// Soma o que dá para revisar sem administrador: grupos `seguro` e
/// `voce_decide`. O grupo `so_para_saber` e os itens que pedem administrador
/// ficam de fora, para o aviso não prometer o que a pessoa não pode limpar.
fn total_para_revisar(itens: &[crate::contrato::Item]) -> u64 {
    itens
        .iter()
        .filter(|i| i.grupo != Grupo::SoParaSaber && !i.precisa_admin)
        .fold(0u64, |t, i| t.saturating_add(i.tamanho_bytes))
}

/// "5,2 GB", "340 MB". Só texto fixo e números: seguro para o aviso.
pub fn formatar_tamanho(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB).replace('.', ",")
    } else {
        format!("{:.0} MB", (b / MB).max(1.0))
    }
}

/// Analisa (só lê) e, se houver o que revisar, mostra a notificação. Grava o
/// resultado. Não apaga, não move e não esvazia nada. Devolve o estado final.
pub fn rodar_so_analisar(
    raizes: &Raizes,
    sistema: &dyn Sistema,
    agora: SystemTime,
    armazem: &Armazem,
    notificador: &dyn Notificador,
    minimo_para_avisar: u64,
) -> EstadoOperacao {
    // Tarefa esquecida depois de desligar o aviso: não faz nada.
    if !armazem.ler().config.ligado {
        return EstadoOperacao::Cancelada;
    }
    let cancelar = AtomicBool::new(false);
    let (estado, bytes) = match analisar(raizes, sistema, agora, &cancelar, |_| {}) {
        Ok(saida) => (EstadoOperacao::Concluida, total_para_revisar(&saida.itens)),
        Err(_) => (EstadoOperacao::Falhou, 0),
    };
    let _ = armazem.mudar(|g| {
        g.ultimo_resultado = Some(UltimoAviso {
            executado_em: Utc::now(),
            estado,
            bytes_encontrados: bytes,
        });
    });
    if estado == EstadoOperacao::Concluida && bytes >= minimo_para_avisar {
        let _ = notificador.avisar(bytes);
    }
    estado
}

/// Pasta onde o aviso guarda a configuração (a pasta do app).
pub fn pasta_do_aviso(raizes: &Raizes) -> PathBuf {
    raizes.local_appdata.join("Varrebit")
}

// ---------------------------------------------------------------------------
// O que o app usa de verdade (e nos builds de teste, só dublês)
// ---------------------------------------------------------------------------

/// Agendamento do app final: o Agendador de Tarefas do Windows. Em build de
/// teste (`raiz-de-teste`) é um dublê em memória: nunca cria tarefa de verdade.
pub fn agendador_do_app() -> Arc<dyn Agendador> {
    #[cfg(feature = "raiz-de-teste")]
    {
        Arc::new(AgendadorEmMemoria::default())
    }
    #[cfg(all(windows, not(feature = "raiz-de-teste")))]
    {
        match std::env::current_exe() {
            Ok(exe) => Arc::new(windows::AgendadorWindows::novo(exe)),
            Err(_) => Arc::new(Indisponivel),
        }
    }
    #[cfg(all(not(windows), not(feature = "raiz-de-teste")))]
    {
        Arc::new(Indisponivel)
    }
}

pub fn notificador_do_app() -> Box<dyn Notificador> {
    #[cfg(feature = "raiz-de-teste")]
    {
        Box::new(Indisponivel)
    }
    #[cfg(all(windows, not(feature = "raiz-de-teste")))]
    {
        Box::new(windows::NotificadorWindows)
    }
    #[cfg(all(not(windows), not(feature = "raiz-de-teste")))]
    {
        Box::new(Indisponivel)
    }
}

/// Sem Agendador nem notificação (sistema sem suporte ou build de teste):
/// tudo recusa, nada acontece.
struct Indisponivel;

impl Agendador for Indisponivel {
    fn criar(&self, _: &ConfigAvisoSemanal) -> Result<(), Falhou> {
        Err(Falhou)
    }
    fn remover(&self) -> Result<(), Falhou> {
        Ok(())
    }
    fn existe(&self) -> bool {
        false
    }
}

impl Notificador for Indisponivel {
    fn avisar(&self, _: u64) -> Result<(), Falhou> {
        Err(Falhou)
    }
}

// ---------------------------------------------------------------------------
// Dublê em memória (testes e builds de teste: nunca toca o Agendador real)
// ---------------------------------------------------------------------------

#[cfg(any(test, feature = "raiz-de-teste"))]
#[derive(Default)]
pub struct AgendadorEmMemoria {
    pub tarefa: Mutex<Option<ConfigAvisoSemanal>>,
    pub recusa: std::sync::atomic::AtomicBool,
}

#[cfg(any(test, feature = "raiz-de-teste"))]
impl Agendador for AgendadorEmMemoria {
    fn criar(&self, config: &ConfigAvisoSemanal) -> Result<(), Falhou> {
        if self.recusa.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Falhou);
        }
        *self.tarefa.lock().unwrap_or_else(|e| e.into_inner()) = Some(config.clone());
        Ok(())
    }

    fn remover(&self) -> Result<(), Falhou> {
        if self.recusa.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Falhou);
        }
        *self.tarefa.lock().unwrap_or_else(|e| e.into_inner()) = None;
        Ok(())
    }

    fn existe(&self) -> bool {
        self.tarefa
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }
}

#[cfg(test)]
mod testes;
