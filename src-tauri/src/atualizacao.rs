//! Atualização do app (`docs/contrato.md`). O plugin de atualização é usado só
//! daqui: a tela chama dois comandos e não ganha permissão nova.
//!
//! Só versão maior que a atual, assinada para aquele número, e cujo instalador
//! traga o mesmo número por dentro. Qualquer dúvida recusa. O arquivo fica
//! aberto, sem deixar gravar nem trocar, da conferência até o Windows abri-lo.

use crate::analise::raizes::Raizes;
use crate::analise::varredura::eh_atalho;
use crate::analise::{registro, Motor, ReservaAtualizacao};
use crate::apagar_dados::IDENTIFICADOR;
use crate::aviso::pasta_do_aviso;
use crate::contrato::*;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Intervalo mínimo entre as consultas feitas sozinhas, ao abrir o app.
const INTERVALO: u64 = 24 * 60 * 60;
const ESPERA_DA_CONSULTA: Duration = Duration::from_secs(15);
const ESPERA_DO_DOWNLOAD: Duration = Duration::from_secs(10 * 60);
/// Limite do texto de novidades que vai para a tela.
const MAXIMO_DE_NOVIDADES: usize = 2000;
/// Resultado da última consulta, na pasta "Varrebit".
pub const ARQUIVO_DA_CONSULTA: &str = "atualizacao.json";

#[derive(Debug, Serialize, Deserialize)]
struct Consulta {
    verificado_em: u64,
    situacao: SituacaoAtualizacao,
    #[serde(default)]
    versao_nova: Option<String>,
    #[serde(default)]
    novidades: Option<String>,
}

fn estado(situacao: SituacaoAtualizacao, atual: &str) -> EstadoAtualizacao {
    EstadoAtualizacao {
        situacao,
        versao_atual: atual.to_string(),
        versao_nova: None,
        novidades: None,
    }
}

/// `major.minor.patch` de uma versão nova aceita: final (sem sufixo) e maior
/// que a atual.
fn versao_aceita(atual: &str, nova: &str) -> Option<[u16; 4]> {
    let atual = Version::parse(atual).ok()?;
    let nova = Version::parse(nova).ok()?;
    if !nova.pre.is_empty() || !nova.build.is_empty() || nova <= atual {
        return None;
    }
    Some([
        u16::try_from(nova.major).ok()?,
        u16::try_from(nova.minor).ok()?,
        u16::try_from(nova.patch).ok()?,
        0,
    ])
}

/// Só instala a versão que a pessoa viu na tela.
fn e_a_vista(vista: &str, achada: &str) -> Result<(), ErroContrato> {
    if vista == achada {
        return Ok(());
    }
    Err(erro(CodigoErro::AtualizacaoMudou))
}

/// Texto puro e curto: sem caracteres de controle.
fn limpar_novidades(texto: &str) -> Option<String> {
    let limpo: String = texto
        .chars()
        .filter(|c| *c == '\n' || !c.is_control())
        .take(MAXIMO_DE_NOVIDADES)
        .collect();
    let limpo = limpo.trim();
    (!limpo.is_empty()).then(|| limpo.to_string())
}

fn agora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A resposta guardada, se a consulta foi há menos de um dia.
fn do_cache(pasta: &Path, agora: u64, atual: &str) -> Option<EstadoAtualizacao> {
    let texto = fs::read(pasta.join(ARQUIVO_DA_CONSULTA)).ok()?;
    let consulta: Consulta = serde_json::from_slice(&texto).ok()?;
    let idade = agora.checked_sub(consulta.verificado_em)?;
    if idade >= INTERVALO {
        return None;
    }
    if consulta.situacao != SituacaoAtualizacao::Disponivel {
        return Some(estado(consulta.situacao, atual));
    }
    // O app pode ter sido atualizado depois da consulta.
    let nova = consulta.versao_nova?;
    Some(match versao_aceita(atual, &nova) {
        Some(_) => EstadoAtualizacao {
            versao_nova: Some(nova),
            novidades: consulta.novidades,
            ..estado(SituacaoAtualizacao::Disponivel, atual)
        },
        None => estado(SituacaoAtualizacao::EmDia, atual),
    })
}

fn guardar(pasta: &Path, agora: u64, resposta: &EstadoAtualizacao) {
    // Erro (ex.: sem internet) não conta como consulta do dia nem apaga o que
    // já foi achado.
    if resposta.situacao == SituacaoAtualizacao::Erro {
        return;
    }
    let consulta = Consulta {
        verificado_em: agora,
        situacao: resposta.situacao,
        versao_nova: resposta.versao_nova.clone(),
        novidades: resposta.novidades.clone(),
    };
    // Sem gravar, a próxima abertura só consulta de novo.
    if let Ok(texto) = serde_json::to_vec(&consulta) {
        let _ = fs::create_dir_all(pasta)
            .and_then(|()| fs::write(pasta.join(ARQUIVO_DA_CONSULTA), texto));
    }
}

/// Consulta o endereço do `tauri.conf.json`. `Ok(None)`: não há versão maior.
async fn consultar(app: &AppHandle) -> Result<Option<Update>, ()> {
    app.updater_builder()
        .timeout(ESPERA_DA_CONSULTA)
        .build()
        .map_err(|_| ())?
        .check()
        .await
        .map_err(|_| registro::linha("atualizacao_consulta_falhou", &[]))
}

/// `automatica`: ao abrir o app, no máximo uma consulta por dia. Não envia
/// nada do computador: só baixa o arquivo que anuncia a última versão.
pub async fn procurar(app: &AppHandle, raizes: &Raizes, automatica: bool) -> EstadoAtualizacao {
    let atual = app.package_info().version.to_string();
    let pasta = pasta_do_aviso(raizes);
    if automatica {
        if let Some(guardada) = do_cache(&pasta, agora(), &atual) {
            return guardada;
        }
    }
    let resposta = match consultar(app).await {
        Err(()) => estado(SituacaoAtualizacao::Erro, &atual),
        Ok(Some(u)) if versao_aceita(&atual, &u.version).is_some() => EstadoAtualizacao {
            novidades: u.body.as_deref().and_then(limpar_novidades),
            versao_nova: Some(u.version),
            ..estado(SituacaoAtualizacao::Disponivel, &atual)
        },
        Ok(_) => estado(SituacaoAtualizacao::EmDia, &atual),
    };
    guardar(&pasta, agora(), &resposta);
    resposta
}

fn pasta_das_atualizacoes(raizes: &Raizes) -> PathBuf {
    raizes.local_appdata.join(IDENTIFICADOR).join("atualizacao")
}

/// Tira instaladores de atualizações anteriores. O que estiver em uso fica.
pub fn limpar_restos(raizes: &Raizes) {
    let pasta = pasta_das_atualizacoes(raizes);
    if fs::symlink_metadata(&pasta).is_ok_and(|m| m.is_dir() && !eh_atalho(&m)) {
        let _ = fs::remove_dir_all(pasta);
    }
}

fn erro(codigo: CodigoErro) -> ErroContrato {
    ErroContrato::novo(codigo)
}

/// Grava o instalador e o reabre sem deixar ninguém gravar nem trocar. A
/// assinatura e a versão são conferidas no que ficou no disco; o arquivo
/// devolvido tem de continuar aberto até o Windows abrir o instalador.
fn gravar_e_conferir(
    pasta: &Path,
    nome: &str,
    bytes: &[u8],
    assinatura_confere: impl Fn(&[u8]) -> bool,
    versao: [u16; 4],
) -> Result<(PathBuf, File), ErroContrato> {
    let indisponivel = |_| erro(CodigoErro::AtualizacaoIndisponivel);
    let pasta = pasta.join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&pasta).map_err(indisponivel)?;
    let caminho = pasta.join(nome);
    File::create_new(&caminho)
        .and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all()))
        .map_err(indisponivel)?;
    let mut preso = abrir_sem_deixar_mudar(&caminho).map_err(indisponivel)?;
    let mut conteudo = Vec::with_capacity(bytes.len());
    preso.read_to_end(&mut conteudo).map_err(indisponivel)?;
    if !assinatura_confere(&conteudo) || versao_do_arquivo(&caminho) != Some(versao) {
        registro::linha("atualizacao_recusada", &[]);
        return Err(erro(CodigoErro::AtualizacaoRecusada));
    }
    Ok((caminho, preso))
}

#[cfg(windows)]
fn abrir_sem_deixar_mudar(caminho: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows::Win32::Storage::FileSystem::FILE_SHARE_READ;
    fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(caminho)
}

#[cfg(not(windows))]
fn abrir_sem_deixar_mudar(caminho: &Path) -> std::io::Result<File> {
    File::open(caminho)
}

/// A versão gravada dentro do executável (recurso de versão do Windows).
#[cfg(windows)]
fn versao_do_arquivo(caminho: &Path) -> Option<[u16; 4]> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoExW, GetFileVersionInfoSizeExW, VerQueryValueW, FILE_VER_GET_NEUTRAL,
        VS_FIXEDFILEINFO,
    };
    let caminho = HSTRING::from(caminho.as_os_str());
    // SAFETY: o bloco tem o tamanho que o Windows pediu, e o ponteiro devolvido
    // aponta para dentro dele; é copiado antes de o bloco ser solto.
    unsafe {
        // "Neutral": só o próprio arquivo, sem um `.mui` de idioma ao lado.
        let mut zero = 0u32;
        let tamanho = GetFileVersionInfoSizeExW(FILE_VER_GET_NEUTRAL, &caminho, &mut zero);
        if tamanho == 0 {
            return None;
        }
        let mut bloco = vec![0u8; tamanho as usize];
        let destino = bloco.as_mut_ptr().cast();
        GetFileVersionInfoExW(FILE_VER_GET_NEUTRAL, &caminho, None, tamanho, destino).ok()?;
        let mut ponteiro = std::ptr::null_mut();
        let mut lidos = 0u32;
        if !VerQueryValueW(bloco.as_ptr().cast(), w!("\\"), &mut ponteiro, &mut lidos).as_bool()
            || (lidos as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = std::ptr::read_unaligned(ponteiro.cast::<VS_FIXEDFILEINFO>());
        let (alto, baixo) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some([
            (alto >> 16) as u16,
            alto as u16,
            (baixo >> 16) as u16,
            baixo as u16,
        ])
    }
}

#[cfg(not(windows))]
fn versao_do_arquivo(_: &Path) -> Option<[u16; 4]> {
    None
}

/// Abre o instalador em modo de atualização. O Windows pede a permissão de
/// administrador; só volta depois da resposta.
#[cfg(windows)]
fn abrir_instalador(caminho: &Path) -> Result<(), ErroContrato> {
    use windows::core::{w, HSTRING};
    use windows::Win32::Foundation::{GetLastError, ERROR_CANCELLED};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{ShellExecuteW, SE_ERR_ACCESSDENIED};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let arquivo = HSTRING::from(caminho.as_os_str());
    // SAFETY: todos os textos vivem até o fim da chamada.
    let (codigo, cancelado) = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let retorno = ShellExecuteW(
            None,
            w!("open"),
            &arquivo,
            // Só a barra de progresso, reabrir no fim e manter os dados.
            w!("/P /R /UPDATE"),
            None,
            SW_SHOWNORMAL,
        );
        (retorno.0 as usize, GetLastError() == ERROR_CANCELLED)
    };
    match codigo {
        c if c > 32 => Ok(()),
        c if cancelado || c == SE_ERR_ACCESSDENIED as usize => Err(erro(CodigoErro::AdminNegado)),
        _ => Err(erro(CodigoErro::AtualizacaoIndisponivel)),
    }
}

#[cfg(not(windows))]
fn abrir_instalador(_: &Path) -> Result<(), ErroContrato> {
    Err(erro(CodigoErro::AtualizacaoIndisponivel))
}

/// Baixa, confere e abre o instalador; depois o app fecha.
pub async fn instalar(
    app: AppHandle,
    motor: Motor,
    raizes: Raizes,
    vista: String,
) -> Result<(), ErroContrato> {
    let _reserva = baixar_e_abrir(&app, &motor, &raizes, &vista).await?;
    app.cleanup_before_exit();
    std::process::exit(0);
}

/// Sempre consulta de novo: a resposta guardada nunca decide o que instalar. A
/// reserva devolvida vale até o app fechar: nenhuma análise ou limpeza começa.
async fn baixar_e_abrir(
    app: &AppHandle,
    motor: &Motor,
    raizes: &Raizes,
    vista: &str,
) -> Result<ReservaAtualizacao, ErroContrato> {
    let reserva = motor.reservar_atualizacao()?;
    let mut update = consultar(app)
        .await
        .ok()
        .flatten()
        .ok_or_else(|| erro(CodigoErro::AtualizacaoIndisponivel))?;
    let atual = app.package_info().version.to_string();
    let versao = versao_aceita(&atual, &update.version)
        .ok_or_else(|| erro(CodigoErro::AtualizacaoRecusada))?;
    e_a_vista(vista, &update.version)?;
    if update.download_url.scheme() != "https" {
        return Err(erro(CodigoErro::AtualizacaoRecusada));
    }
    update.timeout = Some(ESPERA_DO_DOWNLOAD);

    let mut baixado = 0u64;
    let mut ultimo: Option<Instant> = None;
    let tela = app.clone();
    let bytes = update
        .download(
            move |pedaco, total| {
                baixado += pedaco as u64;
                let fim = total == Some(baixado);
                if fim || ultimo.is_none_or(|u| u.elapsed() >= Duration::from_millis(100)) {
                    ultimo = Some(Instant::now());
                    let _ = tela.emit(
                        EVENTO_PROGRESSO_ATUALIZACAO,
                        ProgressoAtualizacao { baixado, total },
                    );
                }
            },
            || {},
        )
        .await
        .map_err(|e| erro(codigo_do_download(&e)))?;

    let nome = format!("Varrebit_{}_x64-setup.exe", update.version);
    let pasta = pasta_das_atualizacoes(raizes);
    tauri::async_runtime::spawn_blocking(move || {
        let (caminho, _preso) = gravar_e_conferir(
            &pasta,
            &nome,
            &bytes,
            |conteudo| update.verify(conteudo).is_ok(),
            versao,
        )?;
        abrir_instalador(&caminho)
    })
    .await
    .map_err(|_| erro(CodigoErro::Interno))??;
    Ok(reserva)
}

/// Só no ensaio da CI (`--features ensaio-atualizacao`, fora do app final):
/// `--ensaio-atualizar <arquivo>` procura e instala sem tela, e escreve o
/// resultado no arquivo.
#[cfg(feature = "ensaio-atualizacao")]
pub fn arquivo_do_ensaio(args: &[String]) -> Option<PathBuf> {
    let posicao = args.iter().position(|a| a == "--ensaio-atualizar")?;
    args.get(posicao + 1).map(PathBuf::from)
}

#[cfg(feature = "ensaio-atualizacao")]
pub async fn ensaiar(app: AppHandle, motor: Motor, raizes: Raizes, arquivo: PathBuf) {
    let resposta = procurar(&app, &raizes, false).await;
    let mut reserva = None;
    let resultado = match resposta.situacao {
        SituacaoAtualizacao::Disponivel => match baixar_e_abrir(
            &app,
            &motor,
            &raizes,
            resposta.versao_nova.as_deref().unwrap_or_default(),
        )
        .await
        {
            Ok(r) => {
                reserva = Some(r);
                "instalando".to_string()
            }
            Err(e) => format!("{:?}", e.codigo),
        },
        outra => format!("{outra:?}"),
    };
    let _ = fs::write(arquivo, resultado);
    drop(reserva);
    app.exit(0);
}

/// Falha de assinatura ou de versão assinada é recusa; o resto é download.
fn codigo_do_download(e: &tauri_plugin_updater::Error) -> CodigoErro {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Minisign(_)
        | E::Base64(_)
        | E::SignatureUtf8(_)
        | E::SignedVersionMismatch { .. }
        | E::MissingSignedVersion => CodigoErro::AtualizacaoRecusada,
        _ => CodigoErro::AtualizacaoIndisponivel,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_instala_a_versao_que_a_pessoa_viu() {
        assert!(e_a_vista("2.1.0", "2.1.0").is_ok());
        for achada in ["2.2.0", "2.0.5", ""] {
            let e = e_a_vista("2.1.0", achada).unwrap_err();
            assert_eq!(e.codigo, CodigoErro::AtualizacaoMudou, "{achada}");
        }
    }

    #[test]
    fn so_aceita_versao_final_e_maior() {
        assert_eq!(versao_aceita("2.0.0", "2.0.1"), Some([2, 0, 1, 0]));
        assert_eq!(versao_aceita("2.0.0", "10.0.0"), Some([10, 0, 0, 0]));
        for nova in ["2.0.0", "1.9.9", "2.0.1-beta", "2.0.1+1", "v2.0.1", "x"] {
            assert_eq!(versao_aceita("2.0.0", nova), None, "{nova}");
        }
    }

    #[test]
    fn novidades_sao_texto_curto_sem_controles() {
        assert_eq!(limpar_novidades("  a\u{1b}[1m\nb\r ").unwrap(), "a[1m\nb");
        assert_eq!(
            limpar_novidades(&"é".repeat(5000)).unwrap().chars().count(),
            2000
        );
        assert_eq!(limpar_novidades(" \r\n"), None);
    }

    fn disponivel(nova: &str) -> EstadoAtualizacao {
        EstadoAtualizacao {
            versao_nova: Some(nova.to_string()),
            ..estado(SituacaoAtualizacao::Disponivel, "2.0.0")
        }
    }

    #[test]
    fn a_consulta_automatica_vale_por_um_dia() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("Varrebit");
        assert!(do_cache(&pasta, 1000, "2.0.0").is_none());
        guardar(&pasta, 1000, &disponivel("2.0.1"));
        let guardada = do_cache(&pasta, 1000 + INTERVALO - 1, "2.0.0").unwrap();
        assert_eq!(guardada.versao_nova.as_deref(), Some("2.0.1"));
        assert!(do_cache(&pasta, 1000 + INTERVALO, "2.0.0").is_none());
        // Relógio voltou: consulta de novo.
        assert!(do_cache(&pasta, 999, "2.0.0").is_none());
        // Já atualizado desde a consulta.
        let depois = do_cache(&pasta, 1001, "2.0.1").unwrap();
        assert_eq!(depois.situacao, SituacaoAtualizacao::EmDia);
        assert_eq!(depois.versao_nova, None);
        fs::write(pasta.join(ARQUIVO_DA_CONSULTA), "lixo").unwrap();
        assert!(do_cache(&pasta, 1001, "2.0.0").is_none());
    }

    #[test]
    fn erro_nao_gasta_a_consulta_do_dia_nem_apaga_a_versao_achada() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("Varrebit");
        let erro = estado(SituacaoAtualizacao::Erro, "2.0.0");
        guardar(&pasta, 1000, &erro);
        assert!(do_cache(&pasta, 1001, "2.0.0").is_none());
        guardar(&pasta, 1000, &disponivel("2.0.1"));
        guardar(&pasta, 1002, &erro);
        let guardada = do_cache(&pasta, 1003, "2.0.0").unwrap();
        assert_eq!(guardada.versao_nova.as_deref(), Some("2.0.1"));
    }

    #[cfg(windows)]
    fn executavel_com_versao() -> (Vec<u8>, [u16; 4]) {
        let notepad = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32")
            .join("notepad.exe");
        // Lida de uma cópia: para os arquivos do System32 o Windows pode
        // responder outra versão.
        let tmp = tempfile::tempdir().unwrap();
        let copia = tmp.path().join("copia.exe");
        fs::copy(&notepad, &copia).unwrap();
        (
            fs::read(notepad).unwrap(),
            versao_do_arquivo(&copia).unwrap(),
        )
    }

    #[cfg(windows)]
    #[test]
    fn o_instalador_conferido_nao_pode_ser_mudado() {
        let tmp = tempfile::tempdir().unwrap();
        let (bytes, versao) = executavel_com_versao();
        let (caminho, preso) =
            gravar_e_conferir(tmp.path(), "x.exe", &bytes, |b| b == bytes, versao).unwrap();
        assert!(fs::write(&caminho, "outro").is_err());
        assert!(fs::remove_file(&caminho).is_err());
        assert!(fs::rename(&caminho, caminho.with_extension("velho")).is_err());
        assert!(fs::rename(caminho.parent().unwrap(), tmp.path().join("outra")).is_err());
        assert_eq!(fs::read(&caminho).unwrap(), bytes);
        drop(preso);
        fs::remove_file(&caminho).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn recusa_assinatura_ou_versao_que_nao_confere() {
        let tmp = tempfile::tempdir().unwrap();
        let (bytes, versao) = executavel_com_versao();
        let outra = [versao[0] + 1, 0, 0, 0];
        for (conteudo, assinatura, esperada) in [
            (bytes.as_slice(), false, versao),
            (bytes.as_slice(), true, outra),
            (b"sem recurso de versao".as_slice(), true, versao),
        ] {
            let r = gravar_e_conferir(tmp.path(), "x.exe", conteudo, |_| assinatura, esperada);
            assert_eq!(r.unwrap_err().codigo, CodigoErro::AtualizacaoRecusada);
        }
    }

    #[test]
    fn os_restos_saem() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Raizes::de_teste(tmp.path()).unwrap();
        let resto = pasta_das_atualizacoes(&r).join("a");
        fs::create_dir_all(&resto).unwrap();
        fs::write(resto.join("x.exe"), "x").unwrap();
        limpar_restos(&r);
        assert!(!pasta_das_atualizacoes(&r).exists());
    }
}
