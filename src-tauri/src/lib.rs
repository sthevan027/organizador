//! Motor do Organizador (limpeza profunda do Windows).
//!
//! Etapa 1: só o contrato e comandos de esqueleto. Nenhum comando apaga
//! arquivos; todos respondem `nao_implementado` até as próximas etapas.

pub mod contrato;

use contrato::*;

fn nao_implementado<T>() -> Result<T, ErroContrato> {
    Err(ErroContrato::novo(CodigoErro::NaoImplementado))
}

#[tauri::command]
fn iniciar_analise() -> Result<RespostaIniciarAnalise, ErroContrato> {
    nao_implementado()
}

#[tauri::command]
fn resultado_analise(analise_id: IdOperacao) -> Result<Analise, ErroContrato> {
    let _ = analise_id;
    nao_implementado()
}

/// Só confere o bloqueio de novo. Não apaga nada.
#[tauri::command]
fn verificar_item(analise_id: IdOperacao, codigo: CodigoItem) -> Result<Item, ErroContrato> {
    let _ = (analise_id, codigo);
    nao_implementado()
}

/// Só calcula a prévia da confirmação. Não apaga nada.
#[tauri::command]
fn previa_limpeza(pedido: PedidoPrevia) -> Result<PreviaLimpeza, ErroContrato> {
    let _ = pedido;
    nao_implementado()
}

#[tauri::command]
fn limpar(pedido: PedidoLimpeza) -> Result<RespostaLimpar, ErroContrato> {
    let _ = pedido;
    nao_implementado()
}

#[tauri::command]
fn resultado_limpeza(limpeza_id: IdOperacao) -> Result<ResultadoLimpeza, ErroContrato> {
    let _ = limpeza_id;
    nao_implementado()
}

#[tauri::command]
fn cancelar(operacao_id: IdOperacao) -> Result<RespostaCancelar, ErroContrato> {
    let _ = operacao_id;
    nao_implementado()
}

#[tauri::command]
fn operacao_atual() -> Result<Option<OperacaoAtual>, ErroContrato> {
    nao_implementado()
}

#[tauri::command]
fn historico(pedido: PedidoHistorico) -> Result<PaginaHistorico, ErroContrato> {
    validar_pedido_historico(&pedido)?;
    nao_implementado()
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
    tauri::Builder::default()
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
