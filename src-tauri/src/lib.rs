//! Motor do Varrebit (limpeza profunda do Windows).
//!
//! Etapa 5: motor de análise (só lê o disco) e motor de limpeza sem
//! administrador, com histórico. Itens que pedem administrador seguem
//! recusados sem o ajudante com administrador (etapa 8). As telas ainda não chamam a limpeza (etapa 6).

pub mod ajudante;
pub mod analise;
pub mod apagar_dados;
pub mod atualizacao;
pub mod aviso;
pub mod contrato;

use analise::raizes::Raizes;
use analise::sistema::SistemaReal;
use analise::{Emissor, Motor};
use contrato::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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

/// Salva a configuração e cria, atualiza ou remove a tarefa do Agendador.
#[tauri::command]
fn aviso_semanal(
    servico: State<'_, aviso::Servico>,
    config: ConfigAvisoSemanal,
) -> Result<EstadoAvisoSemanal, ErroContrato> {
    servico.aplicar(config)
}

/// Só lê o estado do aviso e do agendamento.
#[tauri::command]
fn ler_aviso_semanal(
    servico: State<'_, aviso::Servico>,
) -> Result<EstadoAvisoSemanal, ErroContrato> {
    Ok(servico.estado())
}

/// O app abriu pelo clique na notificação do aviso? `true` uma vez só.
#[tauri::command]
fn aberto_pelo_aviso(aberto: State<'_, AbertoPeloAviso>) -> bool {
    aberto.0.swap(false, Ordering::SeqCst)
}

/// Guarda se o app foi aberto pela notificação, até a tela perguntar.
struct AbertoPeloAviso(AtomicBool);

/// Mostra a janela principal que já estava aberta (inclusive se estava minimizada).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn trazer_janela_para_frente(app: &AppHandle) {
    if let Some(janela) = app.get_webview_window("main") {
        let _ = janela.unminimize();
        let _ = janela.show();
        let _ = janela.set_focus();
    }
}

/// Modos sem janela, chamados pelo Agendador e pelo desinstalador. Devolve o
/// código de saída do processo.
fn rodar_sem_janela(modo: aviso::Modo) -> i32 {
    let com_dados = modo == aviso::Modo::RemoverAvisoEDados;
    if com_dados || modo == aviso::Modo::RemoverAviso {
        return apagar_dados::na_desinstalacao(
            apagar_dados::com_administrador(),
            com_dados,
            || remover_na_desinstalacao(com_dados),
            apagar_dados::avisar_que_ficaram,
        );
    }
    let Ok(raizes) = analise::raizes::raizes_do_processo() else {
        analise::registro::linha("raizes_indisponiveis", &[]);
        return 2;
    };
    let armazem = aviso::Armazem::novo(aviso::pasta_do_aviso(&raizes));
    match modo {
        aviso::Modo::SoAnalisar => {
            let estado = aviso::rodar_so_analisar(
                &raizes,
                &SistemaReal,
                std::time::SystemTime::now(),
                &armazem,
                aviso::notificador_do_app().as_ref(),
                aviso::MINIMO_PARA_AVISAR,
            );
            i32::from(estado == EstadoOperacao::Falhou)
        }
        // Os modos do desinstalador já saíram acima.
        aviso::Modo::Janela | aviso::Modo::RemoverAviso | aviso::Modo::RemoverAvisoEDados => 0,
    }
}

/// Tira o aviso semanal e, se pedido, apaga os dados. Devolve os dois códigos.
fn remover_na_desinstalacao(com_dados: bool) -> (i32, i32) {
    let Ok(raizes) = analise::raizes::raizes_do_processo() else {
        analise::registro::linha("raizes_indisponiveis", &[]);
        return (2, 2);
    };
    let armazem = aviso::Armazem::novo(aviso::pasta_do_aviso(&raizes));
    // O aviso primeiro: removê-lo grava o `aviso.json`.
    let aviso = aviso::remover_aviso(&armazem, aviso::agendador_do_app().as_ref());
    let dados = if com_dados {
        apagar_dados::apagar_dados(&raizes)
    } else {
        0
    };
    (aviso, dados)
}

/// Executa uma ação da lista fixa do item (hoje só `abrir_desinstalar`).
#[tauri::command]
fn executar_acao_item(pedido: PedidoAcaoItem) -> Result<(), ErroContrato> {
    let _ = pedido;
    nao_implementado()
}

/// Liga a hibernação de novo. Espera a permissão do Windows, por isso roda
/// fora da thread principal (a janela não congela).
#[tauri::command]
async fn religar_hibernacao(motor: State<'_, Motor>) -> Result<(), ErroContrato> {
    let motor = motor.inner().clone();
    tauri::async_runtime::spawn_blocking(move || motor.religar_hibernacao())
        .await
        .unwrap_or_else(|_| Err(ErroContrato::novo(CodigoErro::Interno)))
}

/// Procura versão nova. Nunca falha: sem internet, a situação é `erro`.
#[tauri::command]
async fn procurar_atualizacao(
    app: AppHandle,
    raizes: State<'_, Raizes>,
    automatica: bool,
) -> Result<EstadoAtualizacao, ErroContrato> {
    let raizes = raizes.inner().clone();
    Ok(atualizacao::procurar(&app, &raizes, automatica).await)
}

/// Só chamado depois do clique da pessoa. Em caso de sucesso o app fecha.
#[tauri::command]
async fn instalar_atualizacao(
    app: AppHandle,
    motor: State<'_, Motor>,
    raizes: State<'_, Raizes>,
    versao: String,
) -> Result<(), ErroContrato> {
    let motor = motor.inner().clone();
    let raizes = raizes.inner().clone();
    atualizacao::instalar(app, motor, raizes, versao).await
}

pub fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let modo = aviso::modo_dos_argumentos(&args);
    if modo != aviso::Modo::Janela {
        std::process::exit(rodar_sem_janela(modo));
    }
    // App final: só as pastas reais. Build de teste: pasta de teste obrigatória.
    let raizes = match analise::raizes::raizes_do_processo() {
        Ok(r) => r,
        Err(_) => {
            analise::registro::linha("raizes_indisponiveis", &[]);
            std::process::exit(2);
        }
    };
    let servico_aviso = aviso::Servico::novo(
        aviso::Armazem::novo(aviso::pasta_do_aviso(&raizes)),
        aviso::agendador_do_app(),
    );
    let abriu = aviso::abriu_pelo_aviso(&args);
    // Instância única: o plugin vai primeiro e uma segunda abertura sai dentro
    // dele, antes do `setup`. Por isso o Motor só nasce no `setup`: a segunda
    // instância nunca cria um (nem escreve no histórico).
    let builder = tauri::Builder::default();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        trazer_janela_para_frente(app);
        if aviso::abriu_pelo_aviso(&args) {
            // Só avisa a tela; ela decide (se há limpeza rodando, não interrompe).
            let _ = app.emit(EVENTO_ABERTO_PELO_AVISO, ());
        }
    }));
    #[allow(unused_mut)]
    let mut contexto = tauri::generate_context!();
    #[cfg(feature = "ensaio-atualizacao")]
    let ensaio = atualizacao::arquivo_do_ensaio(&args);
    #[cfg(feature = "ensaio-atualizacao")]
    if ensaio.is_some() {
        contexto.config_mut().app.windows.clear();
    }
    builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            atualizacao::limpar_restos(&raizes);
            app.manage(raizes.clone());
            app.manage(Motor::novo(raizes, Arc::new(SistemaReal)));
            #[cfg(feature = "ensaio-atualizacao")]
            if let Some(arquivo) = ensaio {
                tauri::async_runtime::spawn(atualizacao::ensaiar(
                    app.handle().clone(),
                    app.state::<Motor>().inner().clone(),
                    app.state::<Raizes>().inner().clone(),
                    arquivo,
                ));
            }
            Ok(())
        })
        .manage(servico_aviso)
        .manage(AbertoPeloAviso(AtomicBool::new(abriu)))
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
            aberto_pelo_aviso,
            executar_acao_item,
            religar_hibernacao,
            procurar_atualizacao,
            instalar_atualizacao,
        ])
        .run(contexto)
        .expect("erro ao iniciar o Varrebit");
}
