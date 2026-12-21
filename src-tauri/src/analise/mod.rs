//! Motor de análise: só lê o disco e devolve o que poderia ser limpo.
//!
//! Nada aqui apaga, move, cria ou muda arquivo. A limpeza é outra etapa.

pub mod itens;
pub mod raizes;
pub mod registro;
pub mod sistema;
pub mod varredura;

#[cfg(test)]
mod testes;

use crate::contrato::{
    Analise, Bloqueio, CodigoBloqueio, CodigoErro, CodigoItem, ErroContrato, EstadoOperacao, Grupo,
    IdOperacao, Item, OperacaoAtual, ProgressoAnalise, RespostaCancelar, RespostaIniciarAnalise,
    TipoOperacao,
};
use chrono::{DateTime, Utc};
use itens::{bloqueio_agora, recalcular, restos_em_uso, Corpo, Verif, TAREFAS};
use raizes::Raizes;
use sistema::Sistema;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};
use varredura::{Cancelado, Contexto, Pulos};

/// No máximo 10 eventos de progresso por segundo.
const INTERVALO_EVENTOS: Duration = Duration::from_millis(100);
/// Quantas análises o motor guarda na memória.
const MAX_ANALISES_GUARDADAS: usize = 8;

// ---------------------------------------------------------------------------
// A análise em si (sem estado, sem thread: fácil de testar)
// ---------------------------------------------------------------------------

pub struct Passo<'a> {
    pub codigo: &'a str,
    pub concluidos: u32,
    pub total: u32,
    pub bytes: u64,
}

pub struct Saida {
    pub itens: Vec<Item>,
    pub verifs: HashMap<String, Verif>,
    pub pulos: Pulos,
    pub bytes: u64,
}

fn ordem_do_grupo(g: Grupo) -> u8 {
    match g {
        Grupo::Seguro => 0,
        Grupo::VoceDecide => 1,
        Grupo::SoParaSaber => 2,
    }
}

/// Roda todas as tarefas em ordem. Para entre uma tarefa e outra, e dentro
/// das varreduras, assim que `cancelar` vira verdadeiro.
pub fn analisar(
    raizes: &Raizes,
    sistema: &dyn Sistema,
    agora: SystemTime,
    cancelar: &AtomicBool,
    mut progresso: impl FnMut(Passo),
) -> Result<Saida, Cancelado> {
    let total = u32::try_from(TAREFAS.len()).unwrap_or(u32::MAX);
    let mut corpo = Corpo::novo(raizes, sistema, Contexto::novo(cancelar, agora));
    for (i, (codigo, tarefa)) in TAREFAS.iter().enumerate() {
        corpo.ctx.conferir_ja()?;
        progresso(Passo {
            codigo,
            concluidos: u32::try_from(i).unwrap_or(u32::MAX),
            total,
            bytes: corpo.bytes,
        });
        tarefa(&mut corpo)?;
    }
    corpo.ctx.conferir_ja()?;
    let mut itens = std::mem::take(&mut corpo.itens);
    itens.sort_by(|a, b| {
        ordem_do_grupo(a.grupo)
            .cmp(&ordem_do_grupo(b.grupo))
            .then_with(|| b.tamanho_bytes.cmp(&a.tamanho_bytes))
            .then_with(|| a.codigo.0.cmp(&b.codigo.0))
    });
    Ok(Saida {
        itens,
        verifs: corpo.verifs,
        bytes: corpo.bytes,
        pulos: corpo.ctx.pulos,
    })
}

// ---------------------------------------------------------------------------
// Eventos
// ---------------------------------------------------------------------------

pub trait Emissor: Send + Sync + 'static {
    fn emitir(&self, progresso: &ProgressoAnalise);
}

/// Deixa passar no máximo um evento por intervalo.
pub struct Limitador {
    ultimo: Option<Instant>,
}

impl Limitador {
    pub fn novo() -> Self {
        Self { ultimo: None }
    }

    pub fn pode(&mut self, agora: Instant) -> bool {
        match self.ultimo {
            Some(u) if agora.saturating_duration_since(u) < INTERVALO_EVENTOS => false,
            _ => {
                self.ultimo = Some(agora);
                true
            }
        }
    }
}

// ---------------------------------------------------------------------------
// O motor: uma operação por vez, resultado guardado na memória
// ---------------------------------------------------------------------------

struct Atual {
    id: IdOperacao,
    cancelar: Arc<AtomicBool>,
    estado: EstadoOperacao,
    ultimo: ProgressoAnalise,
}

enum Registro {
    EmAndamento,
    Concluida {
        analise: Analise,
        verifs: HashMap<String, Verif>,
    },
    Cancelada,
    Falhou,
}

#[derive(Default)]
struct Estado {
    atual: Option<Atual>,
    /// Da mais antiga para a mais nova.
    analises: Vec<(IdOperacao, Registro)>,
}

impl Estado {
    fn registro(&self, id: &IdOperacao) -> Option<&Registro> {
        self.analises.iter().find(|(i, _)| i == id).map(|(_, r)| r)
    }

    fn registro_mut(&mut self, id: &IdOperacao) -> Option<&mut Registro> {
        self.analises
            .iter_mut()
            .find(|(i, _)| i == id)
            .map(|(_, r)| r)
    }

    fn guardar(&mut self, id: IdOperacao, registro: Registro) {
        self.analises.push((id, registro));
        while self.analises.len() > MAX_ANALISES_GUARDADAS {
            match self
                .analises
                .iter()
                .position(|(_, r)| !matches!(r, Registro::EmAndamento))
            {
                Some(pos) => {
                    self.analises.remove(pos);
                }
                None => break,
            }
        }
    }
}

struct Interno {
    /// "Agora" da análise: trocável só nos testes.
    relogio: fn() -> SystemTime,
    raizes: Raizes,
    sistema: Arc<dyn Sistema + Send>,
    estado: Mutex<Estado>,
}

#[derive(Clone)]
pub struct Motor {
    interno: Arc<Interno>,
}

fn travar(m: &Mutex<Estado>) -> MutexGuard<'_, Estado> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn novo_id() -> IdOperacao {
    IdOperacao(uuid::Uuid::new_v4().to_string())
}

fn evento(
    id: &IdOperacao,
    estado: EstadoOperacao,
    item: Option<&str>,
    concluidos: u32,
    total: u32,
    bytes: u64,
    erro: Option<CodigoErro>,
) -> ProgressoAnalise {
    ProgressoAnalise {
        operacao_id: id.clone(),
        estado,
        item_atual: item.map(|c| CodigoItem(c.to_string())),
        itens_concluidos: concluidos,
        itens_total: Some(total),
        bytes_encontrados: bytes,
        erro,
    }
}

impl Motor {
    pub fn novo(raizes: Raizes, sistema: Arc<dyn Sistema + Send>) -> Self {
        Self::com_relogio(raizes, sistema, SystemTime::now)
    }

    fn com_relogio(
        raizes: Raizes,
        sistema: Arc<dyn Sistema + Send>,
        relogio: fn() -> SystemTime,
    ) -> Self {
        Self {
            interno: Arc::new(Interno {
                relogio,
                raizes,
                sistema,
                estado: Mutex::new(Estado::default()),
            }),
        }
    }

    /// Só nos testes: o relógio vira uma função fixa (arquivos "velhos" sem esperar dias).
    #[cfg(test)]
    pub fn novo_com_relogio(
        raizes: Raizes,
        sistema: Arc<dyn Sistema + Send>,
        relogio: fn() -> SystemTime,
    ) -> Self {
        Self::com_relogio(raizes, sistema, relogio)
    }

    /// Começa a análise em outra thread e volta na hora com o id.
    pub fn iniciar_analise(
        &self,
        emissor: Arc<dyn Emissor>,
    ) -> Result<RespostaIniciarAnalise, ErroContrato> {
        let id = novo_id();
        let cancelar = Arc::new(AtomicBool::new(false));
        {
            let mut estado = travar(&self.interno.estado);
            if estado.atual.is_some() {
                return Err(ErroContrato::novo(CodigoErro::JaExisteOperacaoEmAndamento));
            }
            let total = u32::try_from(TAREFAS.len()).unwrap_or(u32::MAX);
            estado.atual = Some(Atual {
                id: id.clone(),
                cancelar: cancelar.clone(),
                estado: EstadoOperacao::EmAndamento,
                ultimo: evento(&id, EstadoOperacao::EmAndamento, None, 0, total, 0, None),
            });
            estado.guardar(id.clone(), Registro::EmAndamento);
        }
        let interno = self.interno.clone();
        let id_thread = id.clone();
        let disparo = std::thread::Builder::new()
            .name("analise".into())
            .spawn(move || executar(&interno, &id_thread, &cancelar, emissor.as_ref()));
        if disparo.is_err() {
            let mut estado = travar(&self.interno.estado);
            estado.atual = None;
            if let Some(r) = estado.registro_mut(&id) {
                *r = Registro::Falhou;
            }
            return Err(ErroContrato::novo(CodigoErro::Interno));
        }
        Ok(RespostaIniciarAnalise { analise_id: id })
    }

    pub fn resultado_analise(&self, id: &IdOperacao) -> Result<Analise, ErroContrato> {
        let estado = travar(&self.interno.estado);
        match estado.registro(id) {
            None => Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada)),
            Some(Registro::EmAndamento) => Err(ErroContrato::novo(CodigoErro::AnaliseEmAndamento)),
            Some(Registro::Cancelada) => Err(ErroContrato::novo(CodigoErro::OperacaoCancelada)),
            Some(Registro::Falhou) => Err(ErroContrato::novo(CodigoErro::Interno)),
            Some(Registro::Concluida { analise, .. }) => Ok(analise.clone()),
        }
    }

    pub fn operacao_atual(&self) -> Option<OperacaoAtual> {
        let estado = travar(&self.interno.estado);
        estado.atual.as_ref().map(|a| OperacaoAtual {
            operacao_id: a.id.clone(),
            tipo: TipoOperacao::Analise,
            estado: a.estado,
            analise_id: a.id.clone(),
        })
    }

    /// Pede para parar. A análise termina como `cancelada` logo depois.
    pub fn cancelar(
        &self,
        id: &IdOperacao,
        emissor: &dyn Emissor,
    ) -> Result<RespostaCancelar, ErroContrato> {
        let aviso = {
            let mut estado = travar(&self.interno.estado);
            if let Some(a) = estado.atual.as_mut().filter(|a| &a.id == id) {
                a.cancelar.store(true, Ordering::Relaxed);
                a.estado = EstadoOperacao::Cancelando;
                a.ultimo.estado = EstadoOperacao::Cancelando;
                Some(a.ultimo.clone())
            } else {
                let final_ = match estado.registro(id) {
                    None => return Err(ErroContrato::novo(CodigoErro::OperacaoNaoEncontrada)),
                    Some(Registro::EmAndamento) => EstadoOperacao::Cancelando,
                    Some(Registro::Concluida { .. }) => EstadoOperacao::Concluida,
                    Some(Registro::Cancelada) => EstadoOperacao::Cancelada,
                    Some(Registro::Falhou) => EstadoOperacao::Falhou,
                };
                return Ok(RespostaCancelar {
                    operacao_id: id.clone(),
                    estado: final_,
                });
            }
        };
        if let Some(p) = aviso {
            emissor.emitir(&p);
        }
        Ok(RespostaCancelar {
            operacao_id: id.clone(),
            estado: EstadoOperacao::Cancelando,
        })
    }

    /// Confere só o bloqueio de novo (navegador aberto, pasta ilegível).
    /// Para código de sub-item devolve o item pai.
    pub fn verificar_item(
        &self,
        id: &IdOperacao,
        codigo: &CodigoItem,
    ) -> Result<Item, ErroContrato> {
        let (pai, verif) = {
            let estado = travar(&self.interno.estado);
            match estado.registro(id) {
                None => return Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada)),
                Some(Registro::EmAndamento) => {
                    return Err(ErroContrato::novo(CodigoErro::AnaliseEmAndamento))
                }
                Some(Registro::Cancelada) => {
                    return Err(ErroContrato::novo(CodigoErro::OperacaoCancelada))
                }
                Some(Registro::Falhou) => return Err(ErroContrato::novo(CodigoErro::Interno)),
                Some(Registro::Concluida { analise, verifs }) => {
                    let Some(u) = analise.unidade(codigo) else {
                        return Err(ErroContrato::com_item(CodigoErro::ItemDesconhecido, codigo));
                    };
                    (
                        u.item.codigo.clone(),
                        verifs.get(&u.item.codigo.0).cloned().unwrap_or_default(),
                    )
                }
            }
        };
        // Leitura do disco e dos processos fora do cadeado.
        let sistema = self.interno.sistema.as_ref();
        let agora: Option<Bloqueio> = bloqueio_agora(&verif, sistema);
        // Restos de programas: um programa pode ter passado a usar a pasta.
        let em_uso = restos_em_uso(&verif, sistema).unwrap_or_default();
        let mut estado = travar(&self.interno.estado);
        let Some(Registro::Concluida { analise, .. }) = estado.registro_mut(id) else {
            return Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada));
        };
        let Some(item) = analise.itens.iter_mut().find(|i| i.codigo == pai) else {
            return Err(ErroContrato::com_item(CodigoErro::ItemDesconhecido, codigo));
        };
        item.bloqueio = agora;
        for sub in &mut item.sub_itens {
            sub.bloqueio = em_uso.contains(&sub.codigo.0).then_some(Bloqueio {
                codigo: CodigoBloqueio::ProgramaEmUso,
            });
        }
        recalcular(item);
        Ok(item.clone())
    }
}

/// Corpo da thread da análise.
fn executar(interno: &Interno, id: &IdOperacao, cancelar: &AtomicBool, emissor: &dyn Emissor) {
    let inicio = Instant::now();
    registro::linha("iniciada", &[]);
    let total = u32::try_from(TAREFAS.len()).unwrap_or(u32::MAX);
    let mut limitador = Limitador::novo();
    let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        analisar(
            &interno.raizes,
            interno.sistema.as_ref(),
            (interno.relogio)(),
            cancelar,
            |p| {
                let ev = evento(
                    id,
                    if cancelar.load(Ordering::Relaxed) {
                        EstadoOperacao::Cancelando
                    } else {
                        EstadoOperacao::EmAndamento
                    },
                    Some(p.codigo),
                    p.concluidos,
                    p.total,
                    p.bytes,
                    None,
                );
                {
                    let mut estado = travar(&interno.estado);
                    if let Some(a) = estado.atual.as_mut() {
                        a.ultimo = ev.clone();
                    }
                }
                if limitador.pode(Instant::now()) {
                    emissor.emitir(&ev);
                }
            },
        )
    }));

    let (estado_final, erro, bytes, concluidos, registro_final) = match resultado {
        Ok(Ok(saida)) if !cancelar.load(Ordering::Relaxed) => {
            let criada_em: DateTime<Utc> = Utc::now();
            let analise = Analise {
                analise_id: id.clone(),
                criada_em,
                valida_ate: Analise::validade_a_partir_de(criada_em),
                itens: saida.itens,
            };
            registro::linha(
                "concluida",
                &[
                    ("itens", analise.itens.len() as u64),
                    ("bytes", saida.bytes),
                    ("atalhos_pulados", u64::from(saida.pulos.atalhos)),
                    ("sem_permissao", u64::from(saida.pulos.sem_permissao)),
                    ("recentes_fora", saida.pulos.recentes),
                    ("ms", inicio.elapsed().as_millis() as u64),
                ],
            );
            (
                EstadoOperacao::Concluida,
                None,
                saida.bytes,
                total,
                Registro::Concluida {
                    analise,
                    verifs: saida.verifs,
                },
            )
        }
        Ok(_) => {
            registro::linha("cancelada", &[("ms", inicio.elapsed().as_millis() as u64)]);
            (EstadoOperacao::Cancelada, None, 0, 0, Registro::Cancelada)
        }
        Err(_) => {
            registro::linha("falhou", &[]);
            (
                EstadoOperacao::Falhou,
                Some(CodigoErro::Interno),
                0,
                0,
                Registro::Falhou,
            )
        }
    };

    // Guarda o resultado ANTES do último evento: quem ouve o evento já pode
    // pedir `resultado_analise`.
    {
        let mut estado = travar(&interno.estado);
        if let Some(r) = estado.registro_mut(id) {
            *r = registro_final;
        }
        estado.atual = None;
    }
    emissor.emitir(&evento(
        id,
        estado_final,
        None,
        concluidos,
        total,
        bytes,
        erro,
    ));
}
