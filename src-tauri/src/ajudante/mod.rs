//! Ajudante com administrador (tarefa 8).
//!
//! Um processo separado (`organizador-ajudante.exe`), instalado em Program
//! Files, que o app abre **só quando preciso**, com o pedido de permissão do
//! Windows (UAC), e que fecha ao terminar. Nunca fica em segundo plano.
//!
//! Regras:
//! - Lista fixa de ações, por código (veja [`Acao`]). Qualquer outro pedido é
//!   recusado antes de qualquer coisa. O app nunca manda caminho: o ajudante
//!   sabe sozinho onde mexer.
//! - O ajudante valida tudo de novo do lado dele, com as mesmas regras do motor
//!   (nunca segue atalho de pasta, limites de pasta fixos, arquivo recente
//!   fica).
//! - Só roda se de fato estiver elevado; senão recusa.
//! - Sem canal aberto: o pedido vai na linha de comando e a resposta volta no
//!   código de saída do processo (veja [`Saida`]). Nada para outro programa
//!   se passar pelo app ou pelo ajudante.
//!
//! Este módulo é o núcleo, sem Windows: tudo o que toca o sistema fica atrás
//! de [`Ambiente`], para os testes trocarem por dublês.

pub mod cliente;
#[cfg(windows)]
pub mod seguro;
#[cfg(windows)]
pub mod windows;

#[cfg(test)]
mod testes;

use crate::analise::limpeza::{andar, Limites, Veredito};
#[cfg(not(windows))]
use crate::analise::limpeza::{Acum, Apagador};
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

/// Nome do programa do ajudante, ao lado do app.
pub const NOME_DO_PROGRAMA: &str = "organizador-ajudante.exe";

/// Prazo dos temporários do Windows: o mesmo da análise (7 dias).
const SETE_DIAS: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// As únicas ações que o ajudante conhece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    /// Apaga os temporários antigos de `Windows\Temp`.
    TemporariosWindows,
    /// `Dism /Online /Cleanup-Image /StartComponentCleanup` (e nada mais).
    ComponentesWindows,
    /// Desliga a hibernação (apaga o arquivo de hibernação).
    DesligarHibernacao,
    /// Liga a hibernação de novo.
    LigarHibernacao,
}

impl Acao {
    pub const TODAS: [Acao; 4] = [
        Acao::TemporariosWindows,
        Acao::ComponentesWindows,
        Acao::DesligarHibernacao,
        Acao::LigarHibernacao,
    ];

    /// O código que o app manda. Os três primeiros são os códigos dos itens
    /// da análise; o último é o do botão de religar a hibernação.
    pub fn codigo(self) -> &'static str {
        match self {
            Acao::TemporariosWindows => "temporarios_windows",
            Acao::ComponentesWindows => "componentes_windows",
            Acao::DesligarHibernacao => "hibernacao",
            Acao::LigarHibernacao => "religar_hibernacao",
        }
    }

    /// Só o código exato, sem espaço, maiúscula nem caminho.
    pub fn do_codigo(c: &str) -> Option<Acao> {
        Acao::TODAS.into_iter().find(|a| a.codigo() == c)
    }
}

/// O que o ajudante responde, no código de saída do processo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saida {
    /// Feito, sem espaço liberado a informar (ex.: religar a hibernação).
    Feito,
    /// Feito, liberando este tanto, em KiB.
    Liberou(u32),
    /// O pedido não está na lista fixa (ou veio com algo a mais).
    ForaDaLista,
    /// O processo não está elevado.
    SemAdmin,
    /// A ação foi aceita mas o Windows não concluiu.
    Falhou,
}

/// De `BASE_LIBEROU` até `TETO`, o código é `BASE + KiB liberados` (até 256 GiB).
/// Fica numa faixa alta de propósito: os códigos de erro do Windows (como
/// 1223, "cancelado", ou `0xC0000005`, "o programa caiu") ficam fora dela e
/// nunca valem como "liberou espaço".
const BASE_LIBEROU: u32 = 0x1000_0000;
const TETO: u32 = 0x1FFF_FFFF;

impl Saida {
    pub fn codigo(self) -> u32 {
        match self {
            Saida::Feito => 0,
            Saida::ForaDaLista => 2,
            Saida::SemAdmin => 3,
            Saida::Falhou => 4,
            Saida::Liberou(kib) => BASE_LIBEROU.saturating_add(kib).min(TETO),
        }
    }

    /// Lê o código de saída. Qualquer valor desconhecido vale como falha.
    pub fn do_codigo(c: u32) -> Saida {
        match c {
            0 => Saida::Feito,
            2 => Saida::ForaDaLista,
            3 => Saida::SemAdmin,
            c if (BASE_LIBEROU..=TETO).contains(&c) => Saida::Liberou(c - BASE_LIBEROU),
            _ => Saida::Falhou,
        }
    }

    /// Bytes liberados, se a ação deu certo.
    pub fn bytes(self) -> Option<u64> {
        match self {
            Saida::Feito => Some(0),
            Saida::Liberou(kib) => Some(u64::from(kib) * 1024),
            _ => None,
        }
    }

    fn liberou_bytes(bytes: u64) -> Saida {
        let kib = u32::try_from(bytes / 1024).unwrap_or(u32::MAX);
        if kib == 0 {
            Saida::Feito
        } else {
            Saida::Liberou(kib.min(TETO - BASE_LIBEROU))
        }
    }
}

/// Os dois lugares de que o ajudante parte. Vêm do Windows, nunca do pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bases {
    /// `C:\Windows`.
    pub windows: PathBuf,
    /// Raiz do disco do sistema (`C:\`).
    pub disco: PathBuf,
}

/// A ação do Windows não terminou bem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Falha;

/// Tudo o que o ajudante usa do sistema (trocado por dublê nos testes).
pub trait Ambiente {
    /// O processo está mesmo com administrador?
    fn elevado(&self) -> bool;
    fn bases(&self) -> Bases;
    fn agora(&self) -> SystemTime;
    /// Espaço livre do disco do sistema, em bytes.
    fn espaco_livre(&self) -> Option<u64>;
    /// Tamanho do arquivo de hibernação, se existir.
    fn tamanho_da_hibernacao(&self) -> Option<u64>;
    /// `Dism /Online /Cleanup-Image /StartComponentCleanup`.
    fn limpar_componentes(&self) -> Result<(), Falha>;
    /// `powercfg /hibernate on|off`.
    fn hibernacao(&self, ligar: bool) -> Result<(), Falha>;
    /// Só para os testes da corrida de atalho: chamado depois de listar uma
    /// pasta de `Temp` e antes de mexer nos itens dela.
    fn gancho_apagar(&self) -> Option<&dyn Fn(&Path)> {
        None
    }
}

/// Lê os argumentos: só `--acao <codigo>`, exatamente. Qualquer outra forma
/// (a mais, a menos, outro nome, caminho) é recusada.
pub fn acao_dos_argumentos<S: AsRef<str>>(args: &[S]) -> Option<Acao> {
    match args {
        [flag, codigo] if flag.as_ref() == "--acao" => Acao::do_codigo(codigo.as_ref()),
        _ => None,
    }
}

/// O `main` do programa do ajudante. Devolve o código de saída do processo.
pub fn principal() -> i32 {
    // `args_os`: argumento fora de Unicode não derruba o programa, só é recusado.
    let args: Vec<String> = match std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect::<Result<_, _>>()
    {
        Ok(v) => v,
        Err(_) => return Saida::ForaDaLista.codigo() as i32,
    };
    #[cfg(windows)]
    let saida = executar(&args, &windows::AmbienteReal);
    #[cfg(not(windows))]
    let saida = acao_dos_argumentos(&args).map_or(Saida::ForaDaLista, |_| Saida::SemAdmin);
    saida.codigo() as i32
}

/// O ponto de entrada do ajudante: valida e executa. Nunca faz nada fora da lista.
pub fn executar<S: AsRef<str>>(args: &[S], ambiente: &dyn Ambiente) -> Saida {
    let Some(acao) = acao_dos_argumentos(args) else {
        return Saida::ForaDaLista;
    };
    if !ambiente.elevado() {
        return Saida::SemAdmin;
    }
    match acao {
        Acao::TemporariosWindows => temporarios(ambiente),
        Acao::ComponentesWindows => componentes(ambiente),
        Acao::DesligarHibernacao => hibernacao(ambiente, false),
        Acao::LigarHibernacao => hibernacao(ambiente, true),
    }
}

/// Temporários de `Windows\Temp` com mais de 7 dias. As regras de apagar são
/// as do motor (`Apagador`): não segue atalho, só mexe dentro de `Temp`, pula
/// arquivo em uso, recente ou que mudou, e nunca apaga a própria pasta `Temp`.
fn temporarios(a: &dyn Ambiente) -> Saida {
    let bases = a.bases();
    let temp = bases.windows.join("Temp");
    let limites = Limites::para_admin(&bases.windows, &bases.disco);
    if !limites.raiz_permitida(&temp) {
        return Saida::Falhou;
    }
    match andar(&limites, &temp) {
        Veredito::Segue => {}
        // Sem a pasta: não há o que limpar.
        Veredito::Sumiu => return Saida::Feito,
        // Atalho no caminho ou sem permissão: nada é tocado.
        Veredito::Pula(_) => return Saida::Falhou,
    }
    let agora = a.agora();
    #[cfg(windows)]
    {
        // Caminho seguro contra troca de pasta por atalho no meio da limpeza:
        // abre por handle, nunca segue atalho, apaga pelo handle (veja `seguro`).
        let regras = seguro::Regras {
            agora,
            idade: SETE_DIAS,
            gancho: a.gancho_apagar(),
        };
        match seguro::limpar_temp(&temp, &regras) {
            Ok(bytes) => Saida::liberou_bytes(bytes),
            Err(Falha) => Saida::Falhou,
        }
    }
    #[cfg(not(windows))]
    {
        let cancelar = AtomicBool::new(false);
        let apagador = Apagador {
            limites: &limites,
            agora,
            corte: agora,
            cancelar: &cancelar,
        };
        let mut ac = Acum::default();
        apagador.pasta(&temp, true, Some(SETE_DIAS), &mut ac, 0);
        Saida::liberou_bytes(ac.bytes)
    }
}

/// Só a ferramenta oficial, sem `/ResetBase`. Pode demorar e não tem volta.
/// O espaço liberado é a diferença do espaço livre do disco.
fn componentes(a: &dyn Ambiente) -> Saida {
    let antes = a.espaco_livre();
    if a.limpar_componentes().is_err() {
        return Saida::Falhou;
    }
    match (antes, a.espaco_livre()) {
        (Some(antes), Some(depois)) => Saida::liberou_bytes(depois.saturating_sub(antes)),
        _ => Saida::Feito,
    }
}

/// Desligar apaga o arquivo de hibernação: o espaço liberado é o tamanho dele.
fn hibernacao(a: &dyn Ambiente, ligar: bool) -> Saida {
    let tamanho = if ligar {
        None
    } else {
        a.tamanho_da_hibernacao()
    };
    if a.hibernacao(ligar).is_err() {
        return Saida::Falhou;
    }
    match tamanho {
        Some(t) => Saida::liberou_bytes(t),
        None => Saida::Feito,
    }
}

/// Programa do ajudante ao lado do executável dado.
pub fn caminho_do_ajudante(exe_do_app: &Path) -> Option<PathBuf> {
    exe_do_app.parent().map(|p| p.join(NOME_DO_PROGRAMA))
}
