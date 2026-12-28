//! Motor de análise: só lê o disco e devolve o que poderia ser limpo.
//!
//! Nada aqui apaga, move, cria ou muda arquivo. A limpeza é outra etapa.

#[cfg(windows)]
pub(crate) mod aberto;
pub mod historico;
pub mod itens;
pub mod limpeza;
pub mod lixeira;
pub mod raizes;
pub mod registro;
pub mod sistema;
pub mod varredura;

#[cfg(test)]
mod testes;

use crate::contrato::{
    total_selecionado, validar_pedido_historico, validar_pedido_limpeza, validar_pedido_previa,
    Analise, Bloqueio, CodigoBloqueio, CodigoErro, CodigoItem, ErroContrato, EstadoOperacao, Grupo,
    IdOperacao, Item, OperacaoAtual, PaginaHistorico, PedidoHistorico, PedidoLimpeza, PedidoPrevia,
    PreviaLimpeza, ProgressoAnalise, ProgressoLimpeza, RespostaCancelar, RespostaIniciarAnalise,
    RespostaLimpar, ResultadoLimpeza, TipoOperacao,
};
use chrono::{DateTime, Utc};
use historico::Armazenamento;
use itens::{bloqueio_agora, recalcular, restos_em_uso, Corpo, Verif, TAREFAS};
use limpeza::{Admin, Dependencias, Entrada};
use lixeira::Lixeira;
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
    let mut ctx = Contexto::novo(cancelar, agora);
    ctx.fora = raizes.bases_recusadas().into_iter().cloned().collect();
    let mut corpo = Corpo::novo(raizes, sistema, ctx);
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
    /// Progresso da limpeza. Quem só ouve a análise não precisa implementar.
    fn emitir_limpeza(&self, _progresso: &ProgressoLimpeza) {}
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
    tipo: TipoOperacao,
    /// Análise de onde a operação vem (na análise, é o próprio id).
    analise_id: IdOperacao,
    cancelar: Arc<AtomicBool>,
    estado: EstadoOperacao,
    ultimo: ProgressoAnalise,
    ultimo_limpeza: Option<ProgressoLimpeza>,
}

/// O que a tela de confirmação mostrou, para `limpar` conferir.
struct Previa {
    id: IdOperacao,
    /// Só os itens que não serão pulados, em ordem.
    codigos: Vec<CodigoItem>,
    bytes: u64,
}

impl Previa {
    fn confere(&self, pedido: &PedidoLimpeza) -> bool {
        let mut codigos = pedido.codigos.clone();
        codigos.sort_by(|a, b| a.0.cmp(&b.0));
        self.id == pedido.previa_id
            && self.codigos == codigos
            && self.bytes == pedido.confirmacao.bytes_exibidos
    }
}

enum Registro {
    EmAndamento,
    Concluida {
        analise: Analise,
        verifs: HashMap<String, Verif>,
        /// Instante (relógio real) em que a análise terminou. O que nasce
        /// depois disto não estava no que a pessoa viu.
        corte: SystemTime,
        /// A análise já serviu a uma limpeza aceita: não serve a outra.
        usada: bool,
        /// A última prévia pedida: só ela pode virar limpeza.
        previa: Option<Previa>,
    },
    Cancelada,
    Falhou,
}

#[derive(Default)]
struct Estado {
    atual: Option<Atual>,
    /// `religar_hibernacao` em curso: conta como operação em andamento.
    religando: bool,
    atualizando: bool,
    /// Da mais antiga para a mais nova.
    analises: Vec<(IdOperacao, Registro)>,
    /// Limpezas terminadas, da mais antiga para a mais nova.
    limpezas: Vec<ResultadoLimpeza>,
}

impl Estado {
    /// Só uma operação por vez.
    fn livre(&self) -> Result<(), ErroContrato> {
        if self.atualizando {
            return Err(ErroContrato::novo(CodigoErro::AtualizacaoEmAndamento));
        }
        if self.atual.is_some() || self.religando {
            return Err(ErroContrato::novo(CodigoErro::JaExisteOperacaoEmAndamento));
        }
        Ok(())
    }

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
    servicos: Servicos,
    estado: Mutex<Estado>,
}

/// O que o motor usa para mexer fora do disco comum.
struct Servicos {
    lixeira: Arc<dyn Lixeira>,
    admin: Arc<dyn Admin>,
    historico: Arc<Armazenamento>,
}

/// A vaga da atualização: solta quando sai de escopo (inclusive em erro).
pub struct ReservaAtualizacao(Arc<Interno>);

impl Drop for ReservaAtualizacao {
    fn drop(&mut self) {
        travar(&self.0.estado).atualizando = false;
    }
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
        let servicos = servicos_padrao(&raizes);
        Self::com_servicos(raizes, sistema, SystemTime::now, servicos)
    }

    fn com_servicos(
        raizes: Raizes,
        sistema: Arc<dyn Sistema + Send>,
        relogio: fn() -> SystemTime,
        servicos: Servicos,
    ) -> Self {
        Self {
            interno: Arc::new(Interno {
                relogio,
                raizes,
                sistema,
                servicos,
                estado: Mutex::new(Estado::default()),
            }),
        }
    }

    /// Só nos testes: o relógio vira uma função fixa (arquivos "velhos" sem
    /// esperar dias). Lixeira, administrador e histórico são dublês dentro da
    /// pasta de teste.
    #[cfg(test)]
    pub fn novo_com_relogio(
        raizes: Raizes,
        sistema: Arc<dyn Sistema + Send>,
        relogio: fn() -> SystemTime,
    ) -> Self {
        let servicos = servicos_de_teste(&raizes);
        Self::com_servicos(raizes, sistema, relogio, servicos)
    }

    /// Só nos testes: com os dublês escolhidos por quem testa.
    #[cfg(test)]
    pub fn novo_com_dubles(
        raizes: Raizes,
        sistema: Arc<dyn Sistema + Send>,
        relogio: fn() -> SystemTime,
        lixeira: Arc<dyn Lixeira>,
        admin: Arc<dyn Admin>,
        historico: Arc<Armazenamento>,
    ) -> Self {
        let servicos = Servicos {
            lixeira,
            admin,
            historico,
        };
        Self::com_servicos(raizes, sistema, relogio, servicos)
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
            estado.livre()?;
            let total = u32::try_from(TAREFAS.len()).unwrap_or(u32::MAX);
            estado.atual = Some(Atual {
                id: id.clone(),
                tipo: TipoOperacao::Analise,
                analise_id: id.clone(),
                cancelar: cancelar.clone(),
                estado: EstadoOperacao::EmAndamento,
                ultimo: evento(&id, EstadoOperacao::EmAndamento, None, 0, total, 0, None),
                ultimo_limpeza: None,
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
            tipo: a.tipo,
            estado: a.estado,
            analise_id: a.analise_id.clone(),
        })
    }

    /// Pede para parar. A operação termina como `cancelada` logo depois.
    pub fn cancelar(
        &self,
        id: &IdOperacao,
        emissor: &dyn Emissor,
    ) -> Result<RespostaCancelar, ErroContrato> {
        enum Aviso {
            Analise(ProgressoAnalise),
            Limpeza(ProgressoLimpeza),
        }
        let aviso = {
            let mut estado = travar(&self.interno.estado);
            if let Some(a) = estado.atual.as_mut().filter(|a| &a.id == id) {
                a.cancelar.store(true, Ordering::Relaxed);
                a.estado = EstadoOperacao::Cancelando;
                a.ultimo.estado = EstadoOperacao::Cancelando;
                match a.ultimo_limpeza.as_mut() {
                    Some(l) => {
                        l.estado = EstadoOperacao::Cancelando;
                        Aviso::Limpeza(l.clone())
                    }
                    None => Aviso::Analise(a.ultimo.clone()),
                }
            } else {
                let final_ = if let Some(l) = estado.limpezas.iter().find(|l| &l.limpeza_id == id) {
                    l.estado
                } else {
                    match estado.registro(id) {
                        None => return Err(ErroContrato::novo(CodigoErro::OperacaoNaoEncontrada)),
                        Some(Registro::EmAndamento) => EstadoOperacao::Cancelando,
                        Some(Registro::Concluida { .. }) => EstadoOperacao::Concluida,
                        Some(Registro::Cancelada) => EstadoOperacao::Cancelada,
                        Some(Registro::Falhou) => EstadoOperacao::Falhou,
                    }
                };
                return Ok(RespostaCancelar {
                    operacao_id: id.clone(),
                    estado: final_,
                });
            }
        };
        match aviso {
            Aviso::Analise(p) => emissor.emitir(&p),
            Aviso::Limpeza(p) => emissor.emitir_limpeza(&p),
        }
        Ok(RespostaCancelar {
            operacao_id: id.clone(),
            estado: EstadoOperacao::Cancelando,
        })
    }

    // -----------------------------------------------------------------------
    // Limpeza
    // -----------------------------------------------------------------------

    /// Pega a análise guardada para uma prévia (não a gasta).
    fn analise_para_uso(
        &self,
        id: &IdOperacao,
    ) -> Result<(Analise, HashMap<String, Verif>, SystemTime), ErroContrato> {
        let estado = travar(&self.interno.estado);
        match estado.registro(id) {
            None => Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada)),
            Some(Registro::EmAndamento) => Err(ErroContrato::novo(CodigoErro::AnaliseEmAndamento)),
            Some(Registro::Cancelada) => Err(ErroContrato::novo(CodigoErro::OperacaoCancelada)),
            Some(Registro::Falhou) => Err(ErroContrato::novo(CodigoErro::Interno)),
            Some(Registro::Concluida {
                analise,
                verifs,
                corte,
                ..
            }) => Ok((analise.clone(), verifs.clone(), *corte)),
        }
    }

    fn dependencias(&self) -> Dependencias<'_> {
        Dependencias {
            sistema: self.interno.sistema.as_ref(),
            raizes: &self.interno.raizes,
            lixeira: self.interno.servicos.lixeira.as_ref(),
            admin: self.interno.servicos.admin.as_ref(),
        }
    }

    /// O que será feito com cada item agora. Confere de novo; não apaga nada.
    pub fn previa_limpeza(&self, pedido: &PedidoPrevia) -> Result<PreviaLimpeza, ErroContrato> {
        let agora = (self.interno.relogio)();
        let (analise, verifs, corte) = self.analise_para_uso(&pedido.analise_id)?;
        validar_pedido_previa(&analise, pedido, DateTime::<Utc>::from(agora))?;
        let entrada = Entrada {
            analise: &analise,
            verifs: &verifs,
            corte,
            agora,
            codigos: pedido.codigos.clone(),
        };
        let mut previa = limpeza::previa(&entrada, &self.dependencias());
        previa.previa_id = novo_id();
        let mut codigos: Vec<CodigoItem> = previa
            .itens
            .iter()
            .filter(|i| i.sera_pulado.is_none())
            .map(|i| i.codigo.clone())
            .collect();
        codigos.sort_by(|a, b| a.0.cmp(&b.0));
        self.guardar_previa(
            &pedido.analise_id,
            Previa {
                id: previa.previa_id.clone(),
                codigos,
                bytes: previa.bytes_total,
            },
        );
        Ok(previa)
    }

    fn guardar_previa(&self, analise_id: &IdOperacao, nova: Previa) {
        let mut estado = travar(&self.interno.estado);
        if let Some(Registro::Concluida { previa, .. }) = estado.registro_mut(analise_id) {
            *previa = Some(nova);
        }
    }

    /// Só para os testes da limpeza: registra uma prévia com exatamente os itens do
    /// pedido (inclusive os que seriam pulados) e põe o código dela no pedido.
    #[cfg(test)]
    pub(crate) fn previa_de_teste(&self, pedido: &mut PedidoLimpeza) {
        pedido.previa_id = novo_id();
        let mut codigos = pedido.codigos.clone();
        codigos.sort_by(|a, b| a.0.cmp(&b.0));
        let nova = Previa {
            id: pedido.previa_id.clone(),
            codigos,
            bytes: pedido.confirmacao.bytes_exibidos,
        };
        self.guardar_previa(&pedido.analise_id, nova);
    }

    /// Começa a limpeza em outra thread e volta na hora com o id.
    pub fn limpar(
        &self,
        pedido: &PedidoLimpeza,
        emissor: Arc<dyn Emissor>,
    ) -> Result<RespostaLimpar, ErroContrato> {
        let agora = (self.interno.relogio)();
        let limpeza_id = novo_id();
        let cancelar = Arc::new(AtomicBool::new(false));
        let (analise, verifs, corte) = {
            let mut estado = travar(&self.interno.estado);
            let (analise, verifs, corte, usada, previa_ok) =
                match estado.registro(&pedido.analise_id) {
                    None => return Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada)),
                    Some(Registro::EmAndamento) => {
                        return Err(ErroContrato::novo(CodigoErro::AnaliseEmAndamento))
                    }
                    Some(Registro::Cancelada) => {
                        return Err(ErroContrato::novo(CodigoErro::OperacaoCancelada))
                    }
                    Some(Registro::Falhou) => return Err(ErroContrato::novo(CodigoErro::Interno)),
                    Some(Registro::Concluida {
                        analise,
                        verifs,
                        corte,
                        usada,
                        previa,
                    }) => (
                        analise.clone(),
                        verifs.clone(),
                        *corte,
                        *usada,
                        previa.as_ref().is_some_and(|p| p.confere(pedido)),
                    ),
                };
            validar_pedido_limpeza(&analise, pedido, DateTime::<Utc>::from(agora))?;
            // Item que pede administrador sem o ajudante: recusa tudo, antes de gastar a análise.
            if !self.interno.servicos.admin.disponivel() {
                for c in &pedido.codigos {
                    if analise.unidade(c).is_some_and(|u| u.item.precisa_admin) {
                        return Err(ErroContrato::com_item(CodigoErro::NaoImplementado, c));
                    }
                }
            }
            if usada {
                return Err(ErroContrato::novo(CodigoErro::AnaliseJaUsada));
            }
            if !previa_ok {
                return Err(ErroContrato::novo(CodigoErro::PreviaInvalida));
            }
            estado.livre()?;
            if let Some(Registro::Concluida { usada, previa, .. }) =
                estado.registro_mut(&pedido.analise_id)
            {
                *usada = true;
                *previa = None;
            }
            let total = u32::try_from(pedido.codigos.len()).unwrap_or(u32::MAX);
            let inicial = ProgressoLimpeza {
                operacao_id: limpeza_id.clone(),
                estado: EstadoOperacao::EmAndamento,
                item_atual: None,
                itens_concluidos: 0,
                itens_total: Some(total),
                bytes_liberados: 0,
                bytes_enviados_lixeira: 0,
                erro: None,
            };
            estado.atual = Some(Atual {
                id: limpeza_id.clone(),
                tipo: TipoOperacao::Limpeza,
                analise_id: pedido.analise_id.clone(),
                cancelar: cancelar.clone(),
                estado: EstadoOperacao::EmAndamento,
                ultimo: evento(
                    &limpeza_id,
                    EstadoOperacao::EmAndamento,
                    None,
                    0,
                    total,
                    0,
                    None,
                ),
                ultimo_limpeza: Some(inicial),
            });
            (analise, verifs, corte)
        };
        let anunciados = total_selecionado(&analise, &pedido.codigos);
        let codigos = pedido.codigos.clone();
        let interno = self.interno.clone();
        let id_thread = limpeza_id.clone();
        let analise_id = pedido.analise_id.clone();
        let disparo = std::thread::Builder::new()
            .name("limpeza".into())
            .spawn(move || {
                executar_limpeza(
                    &interno,
                    &Tarefa {
                        limpeza_id: id_thread,
                        analise_id,
                        analise,
                        verifs,
                        corte,
                        agora,
                        codigos,
                        anunciados,
                    },
                    &cancelar,
                    emissor.as_ref(),
                );
            });
        if disparo.is_err() {
            travar(&self.interno.estado).atual = None;
            return Err(ErroContrato::novo(CodigoErro::Interno));
        }
        Ok(RespostaLimpar { limpeza_id })
    }

    /// Resultado de uma limpeza terminada: da memória ou do histórico.
    pub fn resultado_limpeza(&self, id: &IdOperacao) -> Result<ResultadoLimpeza, ErroContrato> {
        if let Some(r) = travar(&self.interno.estado)
            .limpezas
            .iter()
            .find(|l| &l.limpeza_id == id)
        {
            return Ok(r.clone());
        }
        // Limpeza que ainda roda: não há resultado, mas também não é "não achei".
        if travar(&self.interno.estado)
            .atual
            .as_ref()
            .is_some_and(|a| &a.id == id && a.tipo == TipoOperacao::Limpeza)
        {
            return Err(ErroContrato::novo(CodigoErro::LimpezaEmAndamento));
        }
        match self.interno.servicos.historico.buscar(id) {
            Ok(Some(r)) => Ok(r),
            Ok(None) => Err(ErroContrato::novo(CodigoErro::OperacaoNaoEncontrada)),
            Err(c) => Err(ErroContrato::novo(c)),
        }
    }

    /// Liga a hibernação de novo, pelo ajudante com administrador. Espera a
    /// resposta da permissão do Windows: chame fora da thread principal.
    /// Sem ajudante ou com a permissão negada (nada mudou): `admin_negado`.
    /// Começou e falhou ou demorou demais: `resultado_incerto`.
    pub fn religar_hibernacao(&self) -> Result<(), ErroContrato> {
        // Reserva a vaga ANTES de chamar o ajudante (a permissão do Windows
        // demora) e solta no fim, mesmo em erro: uma limpeza, uma análise ou
        // um segundo religar não podem começar juntos.
        struct Reserva<'a>(&'a Mutex<Estado>);
        impl Drop for Reserva<'_> {
            fn drop(&mut self) {
                travar(self.0).religando = false;
            }
        }
        {
            let mut estado = travar(&self.interno.estado);
            estado.livre()?;
            estado.religando = true;
        }
        let _reserva = Reserva(&self.interno.estado);
        let admin = &self.interno.servicos.admin;
        if !admin.disponivel() {
            return Err(ErroContrato::novo(CodigoErro::AdminNegado));
        }
        admin
            .executar(crate::ajudante::Acao::LigarHibernacao.codigo())
            .map(|_| ())
            .map_err(|e| {
                ErroContrato::novo(match e {
                    limpeza::FalhaAdmin::Negado => CodigoErro::AdminNegado,
                    limpeza::FalhaAdmin::Incerto => CodigoErro::ResultadoIncerto,
                })
            })
    }

    /// Reserva a vaga para instalar uma atualização: recusa se há análise,
    /// limpeza ou religar em andamento, e impede que comecem enquanto a
    /// reserva viver.
    pub fn reservar_atualizacao(&self) -> Result<ReservaAtualizacao, ErroContrato> {
        let mut estado = travar(&self.interno.estado);
        estado.livre().map_err(|e| {
            ErroContrato::novo(match e.codigo {
                CodigoErro::AtualizacaoEmAndamento => e.codigo,
                _ => CodigoErro::AtualizacaoBloqueadaPorOperacao,
            })
        })?;
        estado.atualizando = true;
        Ok(ReservaAtualizacao(self.interno.clone()))
    }

    pub fn historico(&self, pedido: &PedidoHistorico) -> Result<PaginaHistorico, ErroContrato> {
        let (pagina, por_pagina) = validar_pedido_historico(pedido)?;
        self.interno.servicos.historico.pagina(pagina, por_pagina)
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
                Some(Registro::Concluida {
                    analise, verifs, ..
                }) => {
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
            let criada_em: DateTime<Utc> = DateTime::<Utc>::from((interno.relogio)());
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
                    corte: SystemTime::now(),
                    usada: false,
                    previa: None,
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

// ---------------------------------------------------------------------------
// Corpo da thread da limpeza
// ---------------------------------------------------------------------------

struct Tarefa {
    limpeza_id: IdOperacao,
    analise_id: IdOperacao,
    analise: Analise,
    verifs: HashMap<String, Verif>,
    corte: SystemTime,
    agora: SystemTime,
    codigos: Vec<CodigoItem>,
    anunciados: u64,
}

fn executar_limpeza(interno: &Interno, t: &Tarefa, cancelar: &AtomicBool, emissor: &dyn Emissor) {
    let inicio = Instant::now();
    registro::linha("limpeza_iniciada", &[]);
    let iniciada_em = DateTime::<Utc>::from(t.agora);
    // O resultado fica fora do `catch_unwind`: se algo quebrar, o que já foi
    // feito continua registrado.
    let mut res = limpeza::resultado_inicial(
        t.limpeza_id.clone(),
        t.analise_id.clone(),
        iniciada_em,
        t.anunciados,
    );
    let entrada = Entrada {
        analise: &t.analise,
        verifs: &t.verifs,
        corte: t.corte,
        agora: t.agora,
        codigos: t.codigos.clone(),
    };
    let dep = Dependencias {
        sistema: interno.sistema.as_ref(),
        raizes: &interno.raizes,
        lixeira: interno.servicos.lixeira.as_ref(),
        admin: interno.servicos.admin.as_ref(),
    };
    let mut limitador = Limitador::novo();
    let rodou = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        limpeza::rodar(
            &entrada,
            &dep,
            cancelar,
            &mut res,
            &mut |item, feitos, total, parcial| {
                let ev = ProgressoLimpeza {
                    operacao_id: t.limpeza_id.clone(),
                    estado: if cancelar.load(Ordering::Relaxed) {
                        EstadoOperacao::Cancelando
                    } else {
                        EstadoOperacao::EmAndamento
                    },
                    item_atual: item.cloned(),
                    itens_concluidos: feitos,
                    itens_total: Some(total),
                    bytes_liberados: parcial.bytes_liberados,
                    bytes_enviados_lixeira: parcial.bytes_enviados_lixeira,
                    erro: None,
                };
                if let Some(a) = travar(&interno.estado).atual.as_mut() {
                    a.ultimo_limpeza = Some(ev.clone());
                }
                // O evento final sai depois de guardar o resultado.
                if item.is_some() && limitador.pode(Instant::now()) {
                    emissor.emitir_limpeza(&ev);
                }
            },
        );
    }));
    let falhou = rodou.is_err();
    if falhou {
        registro::linha("limpeza_falhou", &[]);
        res.estado = EstadoOperacao::Falhou;
        res.erros.push(crate::contrato::ErroItem {
            codigo: CodigoItem("limpeza".into()),
            item_pai: None,
            nome: "Limpeza".into(),
            erro: CodigoErro::Interno,
            bytes_nao_apagados: 0,
        });
    }
    res.terminada_em = DateTime::<Utc>::from(SystemTime::now());
    registro::linha(
        "limpeza_terminada",
        &[
            ("apagados", res.apagados.len() as u64),
            ("pulados", res.pulados.len() as u64),
            ("erros", res.erros.len() as u64),
            ("ms", inicio.elapsed().as_millis() as u64),
        ],
    );
    // Histórico e memória ANTES do último evento e antes de liberar a vaga.
    if interno.servicos.historico.gravar(&res).is_err() {
        registro::linha("historico_indisponivel", &[]);
    }
    let final_ = ProgressoLimpeza {
        operacao_id: t.limpeza_id.clone(),
        estado: res.estado,
        item_atual: None,
        itens_concluidos: u32::try_from(res.apagados.len() + res.pulados.len() + res.erros.len())
            .unwrap_or(u32::MAX),
        itens_total: Some(u32::try_from(t.codigos.len()).unwrap_or(u32::MAX)),
        bytes_liberados: res.bytes_liberados,
        bytes_enviados_lixeira: res.bytes_enviados_lixeira,
        erro: falhou.then_some(CodigoErro::Interno),
    };
    {
        let mut estado = travar(&interno.estado);
        estado.limpezas.push(res);
        while estado.limpezas.len() > MAX_ANALISES_GUARDADAS {
            estado.limpezas.remove(0);
        }
        estado.atual = None;
    }
    emissor.emitir_limpeza(&final_);
}

// ---------------------------------------------------------------------------
// Serviços padrão
// ---------------------------------------------------------------------------

/// No app de verdade: Lixeira do Windows e histórico na pasta do usuário.
/// Com a pasta de teste (`raiz-de-teste`), nada disso é tocado.
#[cfg(not(feature = "raiz-de-teste"))]
fn servicos_padrao(raizes: &Raizes) -> Servicos {
    Servicos {
        lixeira: Arc::new(lixeira::LixeiraReal),
        admin: admin_do_app(raizes),
        historico: Arc::new(Armazenamento::novo(raizes.local_appdata.join("Varrebit"))),
    }
}

/// O ajudante com administrador, só se ele estiver instalado em Program Files
/// ao lado do app. Em qualquer outro caso (build de desenvolvimento, pasta
/// copiada), itens que pedem administrador seguem recusados.
#[cfg(all(windows, not(feature = "raiz-de-teste")))]
fn admin_do_app(raizes: &Raizes) -> Arc<dyn Admin> {
    match std::env::current_exe() {
        Ok(exe) => Arc::new(crate::ajudante::cliente::AdminDoAjudante::novo(
            &exe,
            raizes.program_files.clone(),
            Arc::new(crate::ajudante::windows::LancadorUac),
        )),
        Err(_) => Arc::new(limpeza::AdminIndisponivel),
    }
}

#[cfg(all(not(windows), not(feature = "raiz-de-teste")))]
fn admin_do_app(_raizes: &Raizes) -> Arc<dyn Admin> {
    Arc::new(limpeza::AdminIndisponivel)
}

#[cfg(feature = "raiz-de-teste")]
fn servicos_padrao(raizes: &Raizes) -> Servicos {
    servicos_de_teste(raizes)
}

#[cfg(any(test, feature = "raiz-de-teste"))]
fn servicos_de_teste(raizes: &Raizes) -> Servicos {
    Servicos {
        lixeira: Arc::new(lixeira::LixeiraDeTeste::novo(&raizes.disco)),
        admin: Arc::new(limpeza::AdminIndisponivel),
        historico: Arc::new(Armazenamento::novo(raizes.local_appdata.join("Varrebit"))),
    }
}

#[cfg(all(test, not(feature = "raiz-de-teste")))]
mod testes_dos_servicos {
    use super::*;

    #[test]
    fn historico_do_app_fica_na_pasta_do_usuario() {
        let tmp = tempfile::tempdir().unwrap();
        let raizes = Raizes::de_teste(tmp.path()).unwrap();
        let servicos = servicos_padrao(&raizes);
        assert_eq!(
            servicos.historico.pasta(),
            raizes.local_appdata.join("Varrebit")
        );
    }
}
