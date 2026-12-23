//! Abrir, conferir e apagar pelo próprio handle, sem seguir atalho. Usado pela
//! limpeza comum (`limpeza.rs`) e pelo ajudante com administrador
//! (`ajudante/seguro.rs`).

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FileBasicInfo, FileDispositionInfo, GetFileInformationByHandle,
    GetFinalPathNameByHandleW, SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_BASIC_INFO, FILE_DISPOSITION_INFO, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GETFINALPATHNAMEBYHANDLE_FLAGS, OPEN_EXISTING, VOLUME_NAME_DOS,
};

pub(crate) const DELETE: u32 = 0x0001_0000;
pub(crate) const LISTAR: u32 = 0x0000_0001; // FILE_LIST_DIRECTORY
const ACESSO_NEGADO: u32 = 5;
const NAO_ACHOU: [u32; 2] = [2, 3];
const EM_USO: [u32; 2] = [32, 33];
#[derive(Debug)]
pub(crate) enum Erro {
    Sumiu,
    EmUso,
    Negado,
    /// Ponto de reparse, tipo trocado ou fora de `Temp`: nunca é tocado.
    Recusado,
    Outro,
}

pub(crate) struct Aberto {
    pub(crate) h: HANDLE,
    pub(crate) info: BY_HANDLE_FILE_INFORMATION,
    /// Caminho final do handle, em minúsculas e sem `\\` no fim.
    pub(crate) final_: String,
}

impl Drop for Aberto {
    fn drop(&mut self) {
        // SAFETY: handle nosso, fechado uma vez.
        unsafe {
            let _ = CloseHandle(self.h);
        }
    }
}

fn longo(p: &Path) -> Vec<u16> {
    let t = p.as_os_str().to_string_lossy().replace('/', "\\");
    let t = if t.starts_with(r"\\?\") || t.starts_with(r"\\") {
        t
    } else {
        format!(r"\\?\{t}")
    };
    std::ffi::OsStr::new(&t)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn erro_do_windows(e: &windows::core::Error) -> Erro {
    let c = (e.code().0 as u32) & 0xFFFF;
    if NAO_ACHOU.contains(&c) {
        Erro::Sumiu
    } else if EM_USO.contains(&c) {
        Erro::EmUso
    } else if c == ACESSO_NEGADO {
        Erro::Negado
    } else {
        Erro::Outro
    }
}

pub(crate) fn caminho_final(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    loop {
        // SAFETY: o buffer é nosso e tem o tamanho informado.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                h,
                &mut buf,
                GETFINALPATHNAMEBYHANDLE_FLAGS(FILE_NAME_NORMALIZED.0 | VOLUME_NAME_DOS.0),
            )
        } as usize;
        if n == 0 {
            return None;
        }
        if n < buf.len() {
            let t = String::from_utf16_lossy(&buf[..n]).to_lowercase();
            return Some(t.trim_end_matches('\\').to_string());
        }
        buf.resize(n + 1, 0);
    }
}

/// Abre sem seguir atalho e sem deixar ninguém apagar/renomear enquanto
/// estiver aberto. Confere tipo, ponto de reparse e posição, tudo pelo handle.
/// Com `raiz`, o caminho final precisa ficar dentro dela.
pub(crate) fn abrir(
    p: &Path,
    acesso: u32,
    quer_pasta: bool,
    raiz: Option<&str>,
) -> Result<Aberto, Erro> {
    let nome = longo(p);
    // SAFETY: `nome` termina em zero e vive até o fim da chamada.
    let h = unsafe {
        CreateFileW(
            PCWSTR(nome.as_ptr()),
            acesso,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(
                FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0,
            ),
            None,
        )
    }
    .map_err(|e| erro_do_windows(&e))?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: `h` é válido e `info` é nosso.
    let ok = unsafe { GetFileInformationByHandle(h, &mut info) }.is_ok();
    let final_ = caminho_final(h);
    let aberto = Aberto {
        h,
        info,
        final_: final_.clone().unwrap_or_default(),
    };
    if !ok || final_.is_none() {
        return Err(Erro::Outro);
    }
    let attr = info.dwFileAttributes;
    if attr & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(Erro::Recusado);
    }
    if (attr & FILE_ATTRIBUTE_DIRECTORY.0 != 0) != quer_pasta {
        return Err(Erro::Recusado);
    }
    if let Some(r) = raiz {
        let f = &aberto.final_;
        if !(f.starts_with(r) && f[r.len()..].starts_with('\\')) {
            return Err(Erro::Recusado);
        }
    }
    Ok(aberto)
}

pub(crate) fn instante(ft: FILETIME) -> Option<SystemTime> {
    let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
    let seg = ticks / 10_000_000;
    let desde_1601 = Duration::new(seg, ((ticks % 10_000_000) * 100) as u32);
    let epoca = Duration::from_secs(11_644_473_600);
    Some(
        desde_1601
            .checked_sub(epoca)
            .map_or(UNIX_EPOCH, |d| UNIX_EPOCH + d),
    )
}

pub(crate) fn apagar_pelo_handle(h: HANDLE) -> Result<(), Erro> {
    let d = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: `d` é do tamanho informado e vive até o fim da chamada.
    unsafe {
        SetFileInformationByHandle(
            h,
            FileDispositionInfo,
            std::ptr::from_ref(&d).cast::<c_void>(),
            std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    }
    .map_err(|e| erro_do_windows(&e))
}

/// Tira a marca de "somente leitura" pelo handle (zero nos tempos = não muda).
pub(crate) fn soltar_somente_leitura(h: HANDLE, atributos: u32) -> Result<(), Erro> {
    let b = FILE_BASIC_INFO {
        FileAttributes: (atributos & !FILE_ATTRIBUTE_READONLY.0).max(0x80), // NORMAL se ficar vazio
        ..Default::default()
    };
    // SAFETY: `b` é do tamanho informado e vive até o fim da chamada.
    unsafe {
        SetFileInformationByHandle(
            h,
            FileBasicInfo,
            std::ptr::from_ref(&b).cast::<c_void>(),
            std::mem::size_of::<FILE_BASIC_INFO>() as u32,
        )
    }
    .map_err(|e| erro_do_windows(&e))
}
