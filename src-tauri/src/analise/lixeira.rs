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
    use std::path::Path;
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHFileOperationW, FOF_ALLOWUNDO, FOF_NOERRORUI, FOF_NORECURSEREPARSE,
        FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
        SHERB_NOSOUND, SHFILEOPSTRUCTW,
    };

    /// `SHFileOperationW` não entende caminho com mais de 260 caracteres.
    const LIMITE_CAMINHO: usize = 259;

    fn largo(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().collect()
    }

    impl Lixeira for LixeiraReal {
        fn enviar(&self, caminho: &Path) -> Result<(), Recusou> {
            let mut de = largo(caminho);
            if de.is_empty() || de.len() > LIMITE_CAMINHO || de.contains(&0) {
                return Err(Recusou);
            }
            // Lista terminada por dois zeros.
            de.push(0);
            de.push(0);
            // SAFETY: estrutura zerada é válida para SHFILEOPSTRUCTW; `pFrom`
            // aponta para `de`, que vive até depois da chamada.
            let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
            op.wFunc = FO_DELETE;
            op.pFrom = de.as_ptr();
            // Sem FOF_NOCONFIRMATION de propósito: se o Windows não puder
            // mandar para a Lixeira, ele pergunta em vez de apagar de vez.
            op.fFlags = (FOF_ALLOWUNDO
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_WANTNUKEWARNING
                | FOF_NORECURSEREPARSE) as u16;
            // SAFETY: `op` está preenchida e `de` continua viva.
            let r = unsafe { SHFileOperationW(&mut op) };
            let abortou = op.fAnyOperationsAborted;
            if r != 0 || abortou != 0 {
                return Err(Recusou);
            }
            Ok(())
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
                    std::ptr::null_mut(),
                    raiz.as_ptr(),
                    SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
                )
            };
            if r < 0 {
                Err(Recusou)
            } else {
                Ok(())
            }
        }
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
