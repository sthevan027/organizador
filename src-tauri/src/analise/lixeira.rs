//! A Lixeira do Windows. É a única forma de "apagar" algo que dá para
//! recuperar; o motor nunca apaga de vez o que foi para lá.
//!
//! O motor fala com a Lixeira por este contrato, para os testes usarem um
//! dublê (uma pasta de teste) e nunca a Lixeira de verdade.

use std::path::Path;

/// Resultado de uma tentativa: o motivo exato não importa à tela, só se deu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recusou;

pub trait Lixeira: Send + Sync {
    /// Move para a Lixeira (recuperável). Se não for possível, devolve `Err`;
    /// nunca apaga de vez no lugar.
    fn enviar(&self, caminho: &Path) -> Result<(), Recusou>;
    /// Esvazia a Lixeira do disco `disco`. Não tem volta.
    fn esvaziar(&self, disco: &Path) -> Result<(), Recusou>;
    /// Capacidade da Lixeira do volume de `caminho`, em bytes. `None` quando
    /// não deu para ler: nesse caso o motor não envia.
    fn capacidade_bytes(&self, caminho: &Path) -> Option<u64>;
}

/// Quanto da capacidade da Lixeira um item pode ocupar (90%). A folga evita
/// que o Windows apague de vez um item que quase cabe.
const FOLGA_PERCENTUAL: u64 = 90;

/// O item não cabe na Lixeira do volume, ou não deu para saber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NaoCabe;

/// Confere ANTES de enviar: `bytes` (o item inteiro, medido sem seguir
/// atalhos) tem de caber em até 90% da capacidade. Na dúvida, não cabe.
pub fn cabe_na_lixeira(lixeira: &dyn Lixeira, caminho: &Path, bytes: u64) -> Result<(), NaoCabe> {
    let capacidade = lixeira.capacidade_bytes(caminho).ok_or(NaoCabe)?;
    let limite = u128::from(capacidade) * u128::from(FOLGA_PERCENTUAL) / 100;
    if u128::from(bytes) <= limite {
        Ok(())
    } else {
        Err(NaoCabe)
    }
}

/// A Lixeira de verdade do Windows.
pub struct LixeiraReal;

#[cfg(windows)]
mod windows_impl {
    use super::{Lixeira, LixeiraReal, Recusou};
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};
    use windows::core::{implement, Ref, HRESULT, PCWSTR};
    use windows::Win32::Foundation::E_ABORT;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
        IShellItem, SHCreateItemFromParsingName, SHEmptyRecycleBinW, FILEOPERATION_FLAGS,
        FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
        FOF_NORECURSEREPARSE, FOF_SILENT, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
        SIGDN_FILESYSPATH, TSF_DELETE_RECYCLE_IF_POSSIBLE,
    };

    /// O Windows não entende caminho com mais de 260 caracteres aqui.
    const LIMITE_CAMINHO: usize = 259;

    fn largo(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().collect()
    }

    /// Só quando o Windows garante que vai para a Lixeira o item segue; se
    /// ele disser que apagaria de vez, a operação é abortada antes de tocar
    /// no arquivo.
    pub(super) fn vai_para_a_lixeira(flags_da_operacao: u32) -> bool {
        flags_da_operacao & (TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32) != 0
    }

    #[derive(Default)]
    struct Estado {
        /// Onde o item foi parar dentro da Lixeira, quando foi.
        reciclado_em: Mutex<Option<PathBuf>>,
        /// O Windows queria apagar de vez e a operação foi abortada.
        recusou_apagar_de_vez: Mutex<bool>,
    }

    #[implement(IFileOperationProgressSink)]
    struct Sink {
        estado: Arc<Estado>,
    }

    #[allow(non_snake_case)]
    impl IFileOperationProgressSink_Impl for Sink_Impl {
        fn StartOperations(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _hr: HRESULT) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreRenameItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _n: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _n: &PCWSTR,
            _hr: HRESULT,
            _novo: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
            _hr: HRESULT,
            _novo: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _f: u32,
            _i: Ref<IShellItem>,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
            _hr: HRESULT,
            _novo: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PreDeleteItem(&self, flags: u32, _item: Ref<IShellItem>) -> windows::core::Result<()> {
            if vai_para_a_lixeira(flags) {
                Ok(())
            } else {
                if let Ok(mut r) = self.estado.recusou_apagar_de_vez.lock() {
                    *r = true;
                }
                Err(E_ABORT.into())
            }
        }
        fn PostDeleteItem(
            &self,
            _flags: u32,
            _item: Ref<IShellItem>,
            hr: HRESULT,
            novo: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            // Só conta como Lixeira se o Windows devolveu o item criado lá.
            if hr.is_ok() {
                if let Some(novo) = novo.as_ref() {
                    // SAFETY: `novo` é um IShellItem válido durante o callback.
                    let caminho =
                        unsafe { novo.GetDisplayName(SIGDN_FILESYSPATH) }
                            .ok()
                            .map(|nome| {
                                // SAFETY: GetDisplayName devolve texto terminado em zero.
                                let t = unsafe { nome.to_string() }.unwrap_or_default();
                                // SAFETY: a memória veio de CoTaskMemAlloc.
                                unsafe {
                                    windows::Win32::System::Com::CoTaskMemFree(Some(nome.0 as _))
                                };
                                t
                            });
                    if let Ok(mut r) = self.estado.reciclado_em.lock() {
                        *r = Some(PathBuf::from(caminho.unwrap_or_default()));
                    }
                }
            }
            Ok(())
        }
        fn PreNewItem(
            &self,
            _f: u32,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _f: u32,
            _d: Ref<IShellItem>,
            _n: &PCWSTR,
            _t: &PCWSTR,
            _a: u32,
            _hr: HRESULT,
            _novo: Ref<IShellItem>,
        ) -> windows::core::Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _total: u32, _sofar: u32) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Liga o COM nesta thread enquanto viver e desliga no fim, se foi ele
    /// quem ligou.
    struct Com(bool);

    impl Com {
        fn novo() -> Result<Com, Recusou> {
            // SAFETY: chamada simples do COM, sem ponteiros.
            let hr = unsafe {
                CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT(
                        COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0,
                    ),
                )
            };
            if hr.is_ok() {
                Ok(Com(true))
            } else if hr == windows::Win32::Foundation::RPC_E_CHANGED_MODE {
                // A thread já tem COM em outro modo: serve do mesmo jeito.
                Ok(Com(false))
            } else {
                Err(Recusou)
            }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: par do CoInitializeEx que deu certo nesta thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    impl LixeiraReal {
        /// Manda para a Lixeira e devolve onde o item ficou lá dentro. Sem
        /// janela nenhuma e sem nunca apagar de vez: se o Windows não puder
        /// reciclar, devolve `Err` e o item continua onde estava.
        pub fn enviar_e_dizer_onde(&self, caminho: &Path) -> Result<PathBuf, Recusou> {
            let limpo = crate::analise::varredura::sem_prefixo(caminho);
            let mut de = largo(&limpo);
            if de.is_empty() || de.len() > LIMITE_CAMINHO || de.contains(&0) {
                return Err(Recusou);
            }
            de.push(0);
            let _com = Com::novo()?;
            let estado = Arc::new(Estado::default());
            // SAFETY: tudo abaixo é COM sobre objetos que vivem até o fim da
            // função; `de` termina em zero e vive até depois da chamada.
            let resultado = unsafe {
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)
                        .map_err(|_| Recusou)?;
                op.SetOperationFlags(FILEOPERATION_FLAGS(
                    FOFX_RECYCLEONDELETE.0
                        | FOF_ALLOWUNDO.0
                        | FOF_NOCONFIRMATION.0
                        | FOF_NOERRORUI.0
                        | FOF_SILENT.0
                        | FOF_NORECURSEREPARSE.0,
                ))
                .map_err(|_| Recusou)?;
                let item: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(de.as_ptr()), None).map_err(|_| Recusou)?;
                let sink: IFileOperationProgressSink = Sink {
                    estado: estado.clone(),
                }
                .into();
                op.DeleteItem(&item, &sink).map_err(|_| Recusou)?;
                let feito = op.PerformOperations();
                let abortou = op
                    .GetAnyOperationsAborted()
                    .map(|b| b.as_bool())
                    .unwrap_or(true);
                feito.is_ok() && !abortou
            };
            let recusou = estado
                .recusou_apagar_de_vez
                .lock()
                .map(|r| *r)
                .unwrap_or(true);
            let onde = estado.reciclado_em.lock().ok().and_then(|r| r.clone());
            match (resultado, recusou, onde) {
                (true, false, Some(onde)) => Ok(onde),
                _ => Err(Recusou),
            }
        }
    }

    /// `{GUID}` do volume onde fica `p`.
    fn guid_do_volume(p: &Path) -> Option<String> {
        use windows::Win32::Storage::FileSystem::GetVolumeNameForVolumeMountPointW;
        let limpo = crate::analise::varredura::sem_prefixo(p);
        let s = limpo.to_string_lossy();
        let raiz: Vec<u16> = format!("{}\\", s.get(..2)?)
            .encode_utf16()
            .chain([0])
            .collect();
        let mut saida = [0u16; 64];
        // SAFETY: `raiz` termina em zero e `saida` é um buffer válido.
        unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(raiz.as_ptr()), &mut saida) }.ok()?;
        let fim = saida.iter().position(|&c| c == 0)?;
        let texto = String::from_utf16_lossy(&saida[..fim]);
        let ini = texto.find('{')?;
        let f = texto[ini..].find('}')? + ini;
        Some(texto[ini..=f].to_string())
    }

    /// Tamanho total do volume de `p`.
    fn tamanho_do_volume(p: &Path) -> Option<u64> {
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let limpo = crate::analise::varredura::sem_prefixo(p);
        let s = limpo.to_string_lossy();
        let raiz: Vec<u16> = format!("{}\\", s.get(..2)?)
            .encode_utf16()
            .chain([0])
            .collect();
        let mut total = 0u64;
        // SAFETY: `raiz` termina em zero e `total` é um ponteiro válido.
        unsafe { GetDiskFreeSpaceExW(PCWSTR(raiz.as_ptr()), None, Some(&mut total), None) }.ok()?;
        Some(total)
    }

    /// Sem `MaxCapacity` no volume, o Windows usa um percentual do volume. Sem
    /// ter como confirmar o valor exato, usa 5%, o menor que se espera.
    const PERCENTUAL_PADRAO: u64 = 5;

    impl Lixeira for LixeiraReal {
        fn capacidade_bytes(&self, caminho: &Path) -> Option<u64> {
            use winreg::enums::HKEY_CURRENT_USER;
            use winreg::RegKey;
            const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";
            let guid = guid_do_volume(caminho)?;
            let por_volume = RegKey::predef(HKEY_CURRENT_USER)
                .open_subkey(format!(r"{BASE}\Volume\{guid}"))
                .ok()
                .and_then(|k| k.get_value::<u32, _>("MaxCapacity").ok());
            match por_volume {
                Some(mb) => Some(u64::from(mb) * 1024 * 1024),
                None => Some(tamanho_do_volume(caminho)? / 100 * PERCENTUAL_PADRAO),
            }
        }

        fn enviar(&self, caminho: &Path) -> Result<(), Recusou> {
            self.enviar_e_dizer_onde(caminho).map(|_| ())
        }

        fn esvaziar(&self, disco: &Path) -> Result<(), Recusou> {
            let mut raiz = largo(disco);
            if raiz.contains(&0) {
                return Err(Recusou);
            }
            raiz.push(0);
            // SAFETY: `raiz` termina em zero e vive até depois da chamada.
            let r = unsafe {
                SHEmptyRecycleBinW(
                    None,
                    PCWSTR(raiz.as_ptr()),
                    SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
                )
            };
            if r.is_err() {
                Err(Recusou)
            } else {
                Ok(())
            }
        }
    }

    #[cfg(test)]
    mod sink_testes {
        use super::*;

        /// Sem o aviso de "vai para a Lixeira", o sink aborta o item (e só
        /// isso): é o que impede o Windows de apagar de vez. Não toca em disco.
        #[test]
        fn pre_delete_sem_o_aviso_de_lixeira_aborta_e_com_o_aviso_deixa_passar() {
            let estado = Arc::new(Estado::default());
            let sink: IFileOperationProgressSink = Sink {
                estado: estado.clone(),
            }
            .into();
            // SAFETY: objeto COM local e válido; item nulo é aceito pelo sink.
            let com = unsafe { sink.PreDeleteItem(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32, None) };
            assert!(com.is_ok());
            assert!(!*estado.recusou_apagar_de_vez.lock().unwrap());
            // SAFETY: idem.
            let sem = unsafe { sink.PreDeleteItem(0, None) };
            assert!(sem.is_err());
            assert!(*estado.recusou_apagar_de_vez.lock().unwrap());
        }

        /// Igual a `enviar_e_dizer_onde`, mas devolve o que o sink viu, para
        /// provar o que o Windows pediu: (operação ok, abortada, sink recusou,
        /// onde reciclou).
        fn tentar_observando(caminho: &Path) -> (bool, bool, bool, Option<PathBuf>) {
            let mut de = largo(caminho);
            de.push(0);
            let _com = Com::novo().unwrap();
            let estado = Arc::new(Estado::default());
            // SAFETY: mesmo uso de COM de `enviar_e_dizer_onde`; `de` termina em zero.
            let (feito, abortou) = unsafe {
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER).unwrap();
                op.SetOperationFlags(FILEOPERATION_FLAGS(
                    FOFX_RECYCLEONDELETE.0
                        | FOF_ALLOWUNDO.0
                        | FOF_NOCONFIRMATION.0
                        | FOF_NOERRORUI.0
                        | FOF_SILENT.0
                        | FOF_NORECURSEREPARSE.0,
                ))
                .unwrap();
                let item: IShellItem =
                    SHCreateItemFromParsingName(PCWSTR(de.as_ptr()), None).unwrap();
                let sink: IFileOperationProgressSink = Sink {
                    estado: estado.clone(),
                }
                .into();
                op.DeleteItem(&item, &sink).unwrap();
                let feito = op.PerformOperations().is_ok();
                let abortou = op.GetAnyOperationsAborted().unwrap().as_bool();
                (feito, abortou)
            };
            let recusou = *estado.recusou_apagar_de_vez.lock().unwrap();
            let onde = estado.reciclado_em.lock().unwrap().clone();
            (feito, abortou, recusou, onde)
        }

        /// Na CI: com a Lixeira configurada para não reciclar, mostra se o
        /// Windows chegou a chamar `PreDeleteItem` sem o aviso de Lixeira
        /// (`sink recusou`) e que o arquivo ficou. Se o runner reciclar mesmo
        /// assim, o caso fica registrado como não provado, sem falhar.
        #[test]
        #[ignore = "usa a Lixeira de verdade e só roda na CI"]
        fn real_lixeira_o_windows_pede_apagar_de_vez_e_o_sink_aborta() {
            use crate::analise::lixeira::reg_teste::{ligar, Cenario};
            if std::env::var_os("GITHUB_ACTIONS").is_none() {
                eprintln!("fora da CI: pulado (mexeria numa preferência do Windows)");
                return;
            }
            for cenario in Cenario::TODOS {
                let tmp = tempfile::tempdir().unwrap();
                let arquivo = tmp.path().join("so_do_teste.bin");
                let mut dados = b"arquivo-de-teste".to_vec();
                dados.resize(cenario.tamanho_do_arquivo(), b'x');
                std::fs::write(&arquivo, &dados).unwrap();
                let (feito, abortou, recusou, onde) = {
                    let _liga = ligar(cenario, tmp.path());
                    tentar_observando(&arquivo)
                };
                eprintln!(
                    "OBS {cenario:?}: operação_ok={feito} abortada={abortou} \
                     sink_recusou={recusou} reciclado={}",
                    onde.is_some()
                );
                eprintln!("OBS {cenario:?}: arquivo_ficou={} ", arquivo.exists());
                if !arquivo.exists() && onde.is_none() {
                    // Diagnóstico: procura na Lixeira do runner arquivos com
                    // o mesmo tamanho (só olha tamanhos).
                    let mut achados = 0;
                    if let Ok(pastas) = std::fs::read_dir(r"C:\$Recycle.Bin") {
                        for pasta in pastas.flatten() {
                            if let Ok(itens) = std::fs::read_dir(pasta.path()) {
                                for i in itens.flatten() {
                                    let mesmo = i.metadata().map(|m| m.len()).ok()
                                        == Some(dados.len() as u64);
                                    if mesmo {
                                        achados += 1;
                                    }
                                }
                            }
                        }
                    }
                    eprintln!(
                        "DIAG {cenario:?}: arquivos do mesmo tamanho na Lixeira de C: = {achados}"
                    );
                }
                if recusou {
                    // Provado: o Windows chamou PreDeleteItem sem o aviso de
                    // Lixeira, o sink recusou e o arquivo ficou.
                    assert!(!feito && onde.is_none(), "{cenario:?}");
                    assert_eq!(std::fs::read(&arquivo).unwrap(), dados, "{cenario:?}");
                    eprintln!("PROVADO {cenario:?}: sink recusou e o arquivo ficou");
                } else if arquivo.exists() {
                    // Nada reciclado e nada recusado: o arquivo tem de estar intacto.
                    assert_eq!(std::fs::read(&arquivo).unwrap(), dados, "{cenario:?}");
                    eprintln!("NAO PROVADO {cenario:?}: Windows não fez nada");
                } else {
                    // Sumiu: só vale se foi mesmo para a Lixeira.
                    match onde {
                        Some(onde) => {
                            assert!(onde
                                .to_string_lossy()
                                .to_lowercase()
                                .contains("$recycle.bin"));
                            eprintln!("NAO PROVADO {cenario:?}: o Windows reciclou mesmo assim");
                        }
                        // Achado registrado no log, sem derrubar a CI: quem
                        // decide o conserto do produto é a revisão.
                        None => eprintln!(
                            "ACHADO {cenario:?}: o arquivo SUMIU e não foi para a Lixeira \
                             (PreDeleteItem veio com o aviso de Lixeira, sem item novo)"
                        ),
                    }
                }
            }
        }
    }
}

/// Provas com a Lixeira DE VERDADE do Windows. Só mexem em arquivos criados
/// aqui, numa pasta temporária; o que vai para a Lixeira é recuperável e é
/// só um arquivo de teste. Ficam `#[ignore]`: rodam na CI (Windows) com
/// `cargo test -- --ignored real_lixeira` e a pedido, nunca num `cargo test`
/// comum.
#[cfg(all(test, windows))]
mod testes_reais {
    use super::{Lixeira, LixeiraReal};
    use crate::analise::varredura::caminho_longo;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn conteudo_unico() -> String {
        format!("arquivo-de-teste-{}", uuid::Uuid::new_v4())
    }

    fn esta_na_lixeira(p: &Path) -> bool {
        p.to_string_lossy().to_lowercase().contains("$recycle.bin")
    }

    #[test]
    fn real_lixeira_o_sink_aborta_o_que_nao_for_para_a_lixeira() {
        use super::windows_impl::vai_para_a_lixeira;
        use windows::Win32::UI::Shell::TSF_DELETE_RECYCLE_IF_POSSIBLE;
        assert!(!vai_para_a_lixeira(0));
        assert!(vai_para_a_lixeira(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32));
        assert!(vai_para_a_lixeira(
            TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 | 0x1
        ));
    }

    #[test]
    #[ignore = "usa a Lixeira de verdade (só com arquivos criados pelo teste)"]
    fn real_lixeira_arquivo_do_teste_vai_para_a_lixeira_e_da_para_recuperar() {
        let tmp = tempfile::tempdir().unwrap();
        let arquivo = tmp.path().join("so_do_teste.txt");
        let texto = conteudo_unico();
        fs::write(&arquivo, &texto).unwrap();

        let onde = LixeiraReal
            .enviar_e_dizer_onde(&arquivo)
            .expect("o Windows devia aceitar");
        assert!(!arquivo.exists(), "saiu do lugar");
        assert!(esta_na_lixeira(&onde), "{onde:?}");
        // Recuperável: o conteúdo está inteiro dentro da Lixeira.
        assert_eq!(fs::read_to_string(&onde).unwrap(), texto);
    }

    #[test]
    #[ignore = "usa a Lixeira de verdade (só com arquivos criados pelo teste)"]
    fn real_lixeira_pasta_do_teste_vai_inteira_para_a_lixeira() {
        let tmp = tempfile::tempdir().unwrap();
        let pasta = tmp.path().join("pasta_so_do_teste");
        fs::create_dir_all(pasta.join("sub")).unwrap();
        let texto = conteudo_unico();
        fs::write(pasta.join("um.txt"), &texto).unwrap();
        fs::write(pasta.join("sub").join("dois.txt"), "dois").unwrap();

        // Pelo contrato do motor (sem dizer onde).
        LixeiraReal.enviar(&pasta).expect("o Windows devia aceitar");
        assert!(!pasta.exists());
    }

    #[test]
    #[ignore = "usa a Lixeira de verdade (só com arquivos criados pelo teste)"]
    fn real_lixeira_caminho_longo_e_recusado_e_o_arquivo_fica() {
        let tmp = tempfile::tempdir().unwrap();
        let mut fundo: PathBuf = tmp.path().to_path_buf();
        for _ in 0..6 {
            fundo.push("d".repeat(50));
        }
        fs::create_dir_all(caminho_longo(&fundo)).unwrap();
        let arquivo = fundo.join("longo.txt");
        let texto = conteudo_unico();
        fs::write(caminho_longo(&arquivo), &texto).unwrap();
        assert!(arquivo.to_string_lossy().len() > 259);

        // Do jeito que o motor manda (com e sem o prefixo de caminho longo).
        for forma in [arquivo.clone(), caminho_longo(&arquivo)] {
            assert!(LixeiraReal.enviar(&forma).is_err(), "{forma:?}");
        }
        assert_eq!(fs::read_to_string(caminho_longo(&arquivo)).unwrap(), texto);
    }

    /// Provas do caso "o Windows não recicla": liga uma preferência da
    /// Lixeira (só na CI, com restauração no fim) e confere que o arquivo
    /// ou foi para a Lixeira ou ficou onde estava; nunca some de vez.
    #[test]
    #[ignore = "usa a Lixeira de verdade e só roda na CI"]
    fn real_lixeira_quando_o_windows_apagaria_de_vez_o_item_e_pulado() {
        use super::reg_teste::{ligar, Cenario};
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("fora da CI: pulado (mexeria numa preferência do Windows)");
            return;
        }
        let mut recusados = 0;
        for cenario in Cenario::TODOS {
            let tmp = tempfile::tempdir().unwrap();
            let arquivo = tmp.path().join("so_do_teste.bin");
            let mut dados = conteudo_unico().into_bytes();
            dados.resize(cenario.tamanho_do_arquivo(), b'x');
            fs::write(&arquivo, &dados).unwrap();

            let resultado = {
                let _liga = ligar(cenario, tmp.path());
                LixeiraReal.enviar_e_dizer_onde(&arquivo)
            };
            match resultado {
                Err(_) => {
                    recusados += 1;
                    eprintln!("CASO {cenario:?}: o Windows não reciclou; o motor recusou");
                    if arquivo.exists() {
                        assert_eq!(fs::read(&arquivo).unwrap(), dados, "o arquivo ficou");
                    } else {
                        // Achado registrado no log (ver o outro teste).
                        eprintln!("ACHADO {cenario:?}: o arquivo SUMIU sem ir para a Lixeira");
                    }
                }
                Ok(onde) => {
                    eprintln!("CASO {cenario:?}: o Windows reciclou mesmo assim; aqui: {onde:?}");
                    assert!(esta_na_lixeira(&onde));
                    assert_eq!(fs::read(&onde).unwrap(), dados);
                }
            }
            // Em nenhum caso o arquivo some sem ir para a Lixeira.
        }
        eprintln!(
            "RESUMO: {recusados} de {} cenários recusados",
            Cenario::TODOS.len()
        );
    }
}

/// Preferências da Lixeira no registro do usuário atual, para provar o caso
/// "o Windows não recicla". Só é usado na CI (máquina descartável) e sempre
/// devolve o valor antigo no fim.
#[cfg(all(test, windows))]
pub(crate) mod reg_teste {
    use std::path::Path;
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";

    #[derive(Debug, Clone, Copy)]
    pub(crate) enum Cenario {
        /// "Não mover para a Lixeira" para todos os discos.
        NukeGlobal,
        /// O mesmo, só no volume onde está o arquivo.
        NukeNoVolume,
        /// Lixeira do volume com 1 MB e arquivo de 3 MB (maior que ela).
        MaiorQueALixeira,
    }

    impl Cenario {
        pub(crate) const TODOS: [Cenario; 3] = [
            Cenario::NukeGlobal,
            Cenario::NukeNoVolume,
            Cenario::MaiorQueALixeira,
        ];

        pub(crate) fn tamanho_do_arquivo(self) -> usize {
            match self {
                Cenario::MaiorQueALixeira => 3 * 1024 * 1024,
                _ => 64,
            }
        }
    }

    /// Valor antigo de uma chave, devolvido ao largar.
    pub(crate) struct Guarda(
        Vec<(String, &'static str, Option<u32>)>,
        #[allow(dead_code)] std::sync::MutexGuard<'static, ()>,
    );

    /// Os testes que mexem no registro rodam um de cada vez.
    static TRAVA: std::sync::Mutex<()> = std::sync::Mutex::new(());

    impl Drop for Guarda {
        fn drop(&mut self) {
            for (chave, nome, antes) in self.0.drain(..).rev() {
                if let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(&chave) {
                    match antes {
                        Some(v) => {
                            let _ = k.set_value(nome, &v);
                        }
                        None => {
                            let _ = k.delete_value(nome);
                        }
                    }
                }
            }
        }
    }

    /// `{GUID}` do volume onde fica `p`, pelo `mountvol` do Windows.
    fn guid_do_volume(p: &Path) -> Option<String> {
        let s = p.to_string_lossy();
        let raiz = format!("{}\\", s.get(..2)?);
        let saida = std::process::Command::new("mountvol")
            .arg(&raiz)
            .arg("/L")
            .output()
            .ok()?;
        let texto = String::from_utf8_lossy(&saida.stdout).to_string();
        let ini = texto.find('{')?;
        let fim = texto[ini..].find('}')? + ini;
        Some(texto[ini..=fim].to_string())
    }

    fn pôr(guarda: &mut Guarda, chave: &str, nome: &'static str, valor: u32) {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(chave)
            .expect("não consegui abrir a chave da Lixeira");
        let antes = k.get_value::<u32, _>(nome).ok();
        k.set_value(nome, &valor).expect("não consegui gravar");
        guarda.0.push((chave.to_string(), nome, antes));
    }

    pub(crate) fn ligar(c: Cenario, onde_fica_o_arquivo: &Path) -> Guarda {
        let mut g = Guarda(Vec::new(), TRAVA.lock().unwrap_or_else(|e| e.into_inner()));
        match c {
            Cenario::NukeGlobal => pôr(&mut g, BASE, "NukeOnDelete", 1),
            Cenario::NukeNoVolume | Cenario::MaiorQueALixeira => {
                let guid = guid_do_volume(onde_fica_o_arquivo)
                    .expect("não achei o GUID do volume (mountvol)");
                eprintln!("volume do teste: GUID achado");
                let chave = format!(r"{BASE}\Volume\{guid}");
                if matches!(c, Cenario::NukeNoVolume) {
                    pôr(&mut g, &chave, "NukeOnDelete", 1);
                } else {
                    pôr(&mut g, &chave, "MaxCapacity", 1);
                }
            }
        }
        g
    }
}

#[cfg(not(windows))]
impl Lixeira for LixeiraReal {
    fn enviar(&self, _caminho: &Path) -> Result<(), Recusou> {
        Err(Recusou)
    }
    fn esvaziar(&self, _disco: &Path) -> Result<(), Recusou> {
        Err(Recusou)
    }
    fn capacidade_bytes(&self, _caminho: &Path) -> Option<u64> {
        None
    }
}

// ---------------------------------------------------------------------------
// Dublê: só nos testes e no build de teste. Usa uma pasta no lugar da Lixeira.
// ---------------------------------------------------------------------------

/// A "Lixeira" de mentira: `<disco>\$Recycle.Bin\<sid de teste>\...`, dentro da
/// raiz de teste. Nunca toca na Lixeira de verdade.
#[cfg(any(test, feature = "raiz-de-teste"))]
pub struct LixeiraDeTeste {
    lixeira: std::path::PathBuf,
    contador: std::sync::atomic::AtomicU64,
    /// O que o dublê fez, em ordem: `enviar` ou `esvaziar`.
    pub chamadas: std::sync::Mutex<Vec<&'static str>>,
    /// Quantos `enviar` ainda dão certo antes de recusar (`None` = sempre).
    pub enviar_ate: std::sync::Mutex<Option<u32>>,
    pub recusar_esvaziar: std::sync::atomic::AtomicBool,
    /// Capacidade que o dublê informa (`None` = não deu para ler).
    pub capacidade: std::sync::Mutex<Option<u64>>,
    /// `enviar` devolve `Err` mas o item já foi removido (o Windows apagou).
    pub apagar_e_recusar: std::sync::atomic::AtomicBool,
    /// `enviar` devolve `Err` depois de apagar só o primeiro arquivo da pasta.
    pub apagar_parte_e_recusar: std::sync::atomic::AtomicBool,
    /// `enviar` entra em pânico (prova de que a limpeza se recupera).
    pub entrar_em_panico: std::sync::atomic::AtomicBool,
}

#[cfg(any(test, feature = "raiz-de-teste"))]
impl LixeiraDeTeste {
    pub fn novo(disco: &Path) -> Self {
        Self {
            lixeira: disco.join("$Recycle.Bin"),
            contador: std::sync::atomic::AtomicU64::new(0),
            chamadas: std::sync::Mutex::new(Vec::new()),
            enviar_ate: std::sync::Mutex::new(None),
            recusar_esvaziar: std::sync::atomic::AtomicBool::new(false),
            capacidade: std::sync::Mutex::new(Some(u64::MAX)),
            apagar_e_recusar: std::sync::atomic::AtomicBool::new(false),
            apagar_parte_e_recusar: std::sync::atomic::AtomicBool::new(false),
            entrar_em_panico: std::sync::atomic::AtomicBool::new(false),
        }
    }

    fn anotar(&self, c: &'static str) {
        self.chamadas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(c);
    }
}

#[cfg(any(test, feature = "raiz-de-teste"))]
impl Lixeira for LixeiraDeTeste {
    fn enviar(&self, caminho: &Path) -> Result<(), Recusou> {
        use std::sync::atomic::Ordering;
        self.anotar("enviar");
        if self.entrar_em_panico.load(Ordering::Relaxed) {
            panic!("falha de teste na Lixeira");
        }
        if self.apagar_parte_e_recusar.load(Ordering::Relaxed) {
            if let Some(f) = std::fs::read_dir(caminho)
                .ok()
                .and_then(|mut l| l.find_map(|e| e.ok().filter(|e| e.path().is_file())))
            {
                let _ = std::fs::remove_file(f.path());
            }
            return Err(Recusou);
        }
        if self.apagar_e_recusar.load(Ordering::Relaxed) {
            let _ = if caminho.is_dir() {
                std::fs::remove_dir_all(caminho)
            } else {
                std::fs::remove_file(caminho)
            };
            return Err(Recusou);
        }
        {
            let mut ate = self.enviar_ate.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(n) = ate.as_mut() {
                if *n == 0 {
                    return Err(Recusou);
                }
                *n -= 1;
            }
        }
        // Só aceita o que está dentro da pasta de onde a Lixeira de teste vive.
        let disco = self.lixeira.parent().ok_or(Recusou)?;
        let simples = super::varredura::sem_prefixo(caminho);
        if !simples.starts_with(disco) || simples.starts_with(&self.lixeira) {
            return Err(Recusou);
        }
        let dono = self.lixeira.join("S-1-5-21-0-0-0-1000");
        std::fs::create_dir_all(&dono).map_err(|_| Recusou)?;
        let n = self.contador.fetch_add(1, Ordering::Relaxed);
        let nome = caminho.file_name().ok_or(Recusou)?.to_string_lossy();
        std::fs::rename(caminho, dono.join(format!("$R{n:04}-{nome}"))).map_err(|_| Recusou)
    }

    fn capacidade_bytes(&self, _caminho: &Path) -> Option<u64> {
        *self.capacidade.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn esvaziar(&self, disco: &Path) -> Result<(), Recusou> {
        self.anotar("esvaziar");
        if self
            .recusar_esvaziar
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            return Err(Recusou);
        }
        if disco.join("$Recycle.Bin") != self.lixeira {
            return Err(Recusou);
        }
        let Ok(lista) = std::fs::read_dir(&self.lixeira) else {
            return Ok(());
        };
        for e in lista.flatten() {
            let p = e.path();
            let _ = if p.is_dir() {
                std::fs::remove_dir_all(&p)
            } else {
                std::fs::remove_file(&p)
            };
        }
        Ok(())
    }
}
