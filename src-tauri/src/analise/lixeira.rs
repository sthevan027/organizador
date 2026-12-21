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

    impl Lixeira for LixeiraReal {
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

    /// Liga "Não mover para a Lixeira, apagar de uma vez" (NukeOnDelete) só
    /// durante o teste e devolve o valor antigo no fim. Mexe numa preferência
    /// do usuário atual, por isso só roda na CI (GitHub Actions).
    struct ApagarDeUmaVez(Option<u32>);

    const CHAVE: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";

    impl ApagarDeUmaVez {
        fn ligar() -> Option<Self> {
            use winreg::enums::HKEY_CURRENT_USER;
            use winreg::RegKey;
            let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(CHAVE)
                .ok()?;
            let antes = k.get_value::<u32, _>("NukeOnDelete").ok();
            k.set_value("NukeOnDelete", &1u32).ok()?;
            Some(Self(antes))
        }
    }

    impl Drop for ApagarDeUmaVez {
        fn drop(&mut self) {
            use winreg::enums::HKEY_CURRENT_USER;
            use winreg::RegKey;
            if let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(CHAVE) {
                match self.0 {
                    Some(v) => {
                        let _ = k.set_value("NukeOnDelete", &v);
                    }
                    None => {
                        let _ = k.delete_value("NukeOnDelete");
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "usa a Lixeira de verdade e só roda na CI"]
    fn real_lixeira_quando_o_windows_apagaria_de_vez_o_item_e_pulado() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("fora da CI: pulado (mexeria numa preferência do Windows)");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let arquivo = tmp.path().join("so_do_teste.txt");
        let texto = conteudo_unico();
        fs::write(&arquivo, &texto).unwrap();

        let resultado = {
            let _liga = ApagarDeUmaVez::ligar().expect("não consegui ligar a preferência");
            LixeiraReal.enviar_e_dizer_onde(&arquivo)
        };
        match resultado {
            Err(_) => {
                eprintln!("CASO: o Windows quis apagar de vez; o motor recusou");
                assert_eq!(
                    fs::read_to_string(&arquivo).unwrap(),
                    texto,
                    "o arquivo ficou"
                );
            }
            Ok(onde) => {
                eprintln!("CASO: o Windows reciclou mesmo assim; aqui: {onde:?}");
                assert!(esta_na_lixeira(&onde));
                assert_eq!(fs::read_to_string(&onde).unwrap(), texto);
            }
        }
        // Em nenhum caso o arquivo some sem ir para a Lixeira.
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
