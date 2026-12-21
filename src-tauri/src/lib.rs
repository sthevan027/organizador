//! Motor do Organizador (limpeza profunda do Windows).
//!
//! Etapa 5: motor de análise (só lê o disco) e motor de limpeza sem
//! administrador, com histórico. Itens que pedem administrador seguem
//! recusados até a etapa 8. As telas ainda não chamam a limpeza (etapa 6).

pub mod analise;
pub mod contrato;

use analise::sistema::SistemaReal;
use analise::{Emissor, Motor};
use contrato::*;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

/// Manda o progresso da análise para a tela (evento `analise:progresso`).
struct EmissorTauri(AppHandle);

impl Emissor for EmissorTauri {
    fn emitir(&self, progresso: &ProgressoAnalise) {
        // Se a tela sumiu, não há ninguém para avisar: segue sem erro.
        let _ = self.0.emit(EVENTO_PROGRESSO_ANALISE, progresso);
    }

    fn emitir_limpeza(&self, progresso: &ProgressoLimpeza) {
        let _ = self.0.emit(EVENTO_PROGRESSO_LIMPEZA, progresso);
    }
}

fn nao_implementado<T>() -> Result<T, ErroContrato> {
    Err(ErroContrato::novo(CodigoErro::NaoImplementado))
}

/// Começa a análise (só leitura) e volta na hora com o id.
#[tauri::command]
fn iniciar_analise(
    motor: State<'_, Motor>,
    app: AppHandle,
) -> Result<RespostaIniciarAnalise, ErroContrato> {
    motor.iniciar_analise(Arc::new(EmissorTauri(app)))
}

#[tauri::command]
fn resultado_analise(
    motor: State<'_, Motor>,
    analise_id: IdOperacao,
) -> Result<Analise, ErroContrato> {
    motor.resultado_analise(&analise_id)
}

/// Só confere o bloqueio de novo. Não apaga nada.
#[tauri::command]
fn verificar_item(
    motor: State<'_, Motor>,
    analise_id: IdOperacao,
    codigo: CodigoItem,
) -> Result<Item, ErroContrato> {
    motor.verificar_item(&analise_id, &codigo)
}

/// Só calcula a prévia da confirmação. Não apaga nada.
#[tauri::command]
fn previa_limpeza(
    motor: State<'_, Motor>,
    pedido: PedidoPrevia,
) -> Result<PreviaLimpeza, ErroContrato> {
    motor.previa_limpeza(&pedido)
}

/// Começa a limpeza dos itens confirmados e volta na hora com o id.
#[tauri::command]
fn limpar(
    motor: State<'_, Motor>,
    app: AppHandle,
    pedido: PedidoLimpeza,
) -> Result<RespostaLimpar, ErroContrato> {
    motor.limpar(&pedido, Arc::new(EmissorTauri(app)))
}

#[tauri::command]
fn resultado_limpeza(
    motor: State<'_, Motor>,
    limpeza_id: IdOperacao,
) -> Result<ResultadoLimpeza, ErroContrato> {
    motor.resultado_limpeza(&limpeza_id)
}

/// Cancela a análise ou a limpeza em andamento.
#[tauri::command]
fn cancelar(
    motor: State<'_, Motor>,
    app: AppHandle,
    operacao_id: IdOperacao,
) -> Result<RespostaCancelar, ErroContrato> {
    motor.cancelar(&operacao_id, &EmissorTauri(app))
}

#[tauri::command]
fn operacao_atual(motor: State<'_, Motor>) -> Result<Option<OperacaoAtual>, ErroContrato> {
    Ok(motor.operacao_atual())
}

#[tauri::command]
fn historico(
    motor: State<'_, Motor>,
    pedido: PedidoHistorico,
) -> Result<PaginaHistorico, ErroContrato> {
    motor.historico(&pedido)
}

#[tauri::command]
fn aviso_semanal(config: ConfigAvisoSemanal) -> Result<EstadoAvisoSemanal, ErroContrato> {
    validar_config_aviso(&config)?;
    nao_implementado()
}

#[tauri::command]
fn ler_aviso_semanal() -> Result<EstadoAvisoSemanal, ErroContrato> {
    nao_implementado()
}

/// Executa uma ação da lista fixa do item (hoje só `abrir_desinstalar`).
#[tauri::command]
fn executar_acao_item(pedido: PedidoAcaoItem) -> Result<(), ErroContrato> {
    let _ = pedido;
    nao_implementado()
}

pub fn run() {
    // App final: só as pastas reais. Build de teste: pasta de teste obrigatória.
    let raizes = match analise::raizes::raizes_do_processo() {
        Ok(r) => r,
        Err(_) => {
            analise::registro::linha("raizes_indisponiveis", &[]);
            std::process::exit(2);
        }
    };
    let motor = Motor::novo(raizes, Arc::new(SistemaReal));
    tauri::Builder::default()
        .manage(motor)
        .invoke_handler(tauri::generate_handler![
            iniciar_analise,
            resultado_analise,
            verificar_item,
            previa_limpeza,
            limpar,
            resultado_limpeza,
            cancelar,
            operacao_atual,
            historico,
            aviso_semanal,
            ler_aviso_semanal,
            executar_acao_item,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Organizador");
}
