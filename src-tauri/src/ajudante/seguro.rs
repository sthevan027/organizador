//! Apagar `Windows\Temp` com administrador, sem corrida de atalho (B8).
//!
//! Por que não basta conferir o caminho antes de apagar: qualquer usuário comum
//! pode criar pastas dentro de `Windows\Temp` e, no meio da limpeza, trocar uma
//! pasta por uma junção para outro lugar. Apagar "por caminho" seguiria a
//! junção, com administrador. Aqui nada é decidido por caminho:
//!
//! - Cada pasta e cada arquivo é **aberto** com `FILE_FLAG_OPEN_REPARSE_POINT`
//!   (abre o atalho em si, nunca o destino). Ponto de reparse: pula.
//! - Tipo, idade e tamanho vêm do **próprio handle** que vai apagar, nunca de
//!   uma varredura anterior.
//! - O caminho final do handle (`GetFinalPathNameByHandle`) precisa estar dentro
//!   de `Windows\Temp`. Fora: pula.
//! - Cada pasta fica **aberta, sem `FILE_SHARE_DELETE`**, enquanto trabalhamos
//!   nela: ninguém a renomeia nem a troca por junção durante a listagem e as
//!   aberturas dos filhos. Os pais ficam presos da raiz até ela.
//! - Apaga pelo handle (`FileDispositionInfo`), não pelo caminho.
//!
//! Escolha de escopo: subpastas continuam sendo limpas (com este caminho
//! seguro), não só os arquivos soltos na raiz.

use super::Falha;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FileBasicInfo, FileDispositionInfo, GetFileInformationByHandle,
    GetFinalPathNameByHandleW, SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_BASIC_INFO, FILE_DISPOSITION_INFO, FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, GETFINALPATHNAMEBYHANDLE_FLAGS, OPEN_EXISTING,
    VOLUME_NAME_DOS,
};

const DELETE: u32 = 0x0001_0000;
const LISTAR: u32 = 0x0000_0001; // FILE_LIST_DIRECTORY
const ACESSO_NEGADO: u32 = 5;
const NAO_ACHOU: [u32; 2] = [2, 3];
const EM_USO: [u32; 2] = [32, 33];
const FUNDO_MAXIMO: u32 = 32;

/// Gancho só para os testes: chamado depois de listar uma pasta e antes de
/// mexer nos itens dela (onde a corrida acontece).
pub type Gancho<'a> = &'a dyn Fn(&Path);

pub struct Regras<'a> {
    pub agora: SystemTime,
    /// Só apaga o que tem mais que isto.
    pub idade: Duration,
    pub gancho: Option<Gancho<'a>>,
}

#[derive(Debug)]
enum Erro {
    Sumiu,
    EmUso,
    Negado,
    /// Ponto de reparse, tipo trocado ou fora de `Temp`: nunca é tocado.
    Recusado,
    Outro,
}

struct Aberto {
    h: HANDLE,
    info: BY_HANDLE_FILE_INFORMATION,
    final_: String,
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

fn caminho_final(h: HANDLE) -> Option<String> {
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
/// `raiz` é o caminho final de `Windows\Temp` (vazio ao abrir a própria raiz).
fn abrir(p: &Path, acesso: u32, quer_pasta: bool, raiz: Option<&str>) -> Result<Aberto, Erro> {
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

fn instante(ft: FILETIME) -> Option<SystemTime> {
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

/// Mexeu há mais de `idade`? Data de criação ou de escrita, a mais nova.
fn velho_o_bastante(info: &BY_HANDLE_FILE_INFORMATION, r: &Regras) -> bool {
    let (Some(c), Some(m)) = (
        instante(info.ftCreationTime),
        instante(info.ftLastWriteTime),
    ) else {
        return false;
    };
    let data = c.max(m);
    if data > r.agora {
        return false;
    }
    r.agora.duration_since(data).is_ok_and(|d| d > r.idade)
}

fn apagar_pelo_handle(h: HANDLE) -> Result<(), Erro> {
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
fn soltar_somente_leitura(h: HANDLE, atributos: u32) -> Result<(), Erro> {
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

pub struct Limpador<'a> {
    raiz: String,
    regras: &'a Regras<'a>,
    pub bytes: u64,
}

/// Limpa o conteúdo de `temp` (a pasta em si fica). `Err` se `temp` não puder
/// ser aberta com segurança (atalho, fora do lugar); nesse caso nada é tocado.
pub fn limpar_temp(temp: &Path, regras: &Regras) -> Result<u64, Falha> {
    let raiz = match abrir(temp, LISTAR | FILE_READ_ATTRIBUTES.0, true, None) {
        Ok(r) => r,
        Err(Erro::Sumiu) => return Ok(0),
        Err(_) => return Err(Falha),
    };
    let mut l = Limpador {
        raiz: raiz.final_.clone(),
        regras,
        bytes: 0,
    };
    l.conteudo(temp, 0);
    drop(raiz);
    Ok(l.bytes)
}

impl Limpador<'_> {
    /// `dir` já está aberto (preso) por quem chamou.
    fn conteudo(&mut self, dir: &Path, fundo: u32) -> bool {
        if fundo > FUNDO_MAXIMO {
            return false;
        }
        let Ok(lista) = std::fs::read_dir(crate::analise::varredura::caminho_longo(dir)) else {
            return false;
        };
        let entradas: Vec<(PathBuf, bool)> = lista
            .flatten()
            .map(|e| {
                let eh_pasta = e.file_type().is_ok_and(|t| t.is_dir());
                (dir.join(e.file_name()), eh_pasta)
            })
            .collect();
        if let Some(g) = self.regras.gancho {
            g(dir);
        }
        let mut sobrou = false;
        for (p, eh_pasta) in entradas {
            let apagado = if eh_pasta {
                self.pasta(&p, fundo + 1)
            } else {
                self.arquivo(&p)
            };
            sobrou |= !apagado;
        }
        !sobrou
    }

    /// Devolve `true` se o item não existe mais.
    fn arquivo(&mut self, p: &Path) -> bool {
        let aberto = match abrir(
            p,
            DELETE | FILE_READ_ATTRIBUTES.0 | FILE_WRITE_ATTRIBUTES.0,
            false,
            Some(&self.raiz),
        ) {
            Ok(a) => a,
            Err(Erro::Sumiu) => return true,
            Err(_) => return false,
        };
        self.apagar_arquivo_aberto(&aberto)
    }

    fn apagar_arquivo_aberto(&mut self, a: &Aberto) -> bool {
        // Link duro: apagar o nome não libera espaço. Fica.
        if a.info.nNumberOfLinks > 1 || !velho_o_bastante(&a.info, self.regras) {
            return false;
        }
        // "Somente leitura" não deixa apagar: a marca sai pelo mesmo handle.
        if a.info.dwFileAttributes & FILE_ATTRIBUTE_READONLY.0 != 0
            && soltar_somente_leitura(a.h, a.info.dwFileAttributes).is_err()
        {
            return false;
        }
        let tamanho = (u64::from(a.info.nFileSizeHigh) << 32) | u64::from(a.info.nFileSizeLow);
        match apagar_pelo_handle(a.h) {
            Ok(()) => {
                self.bytes += tamanho;
                true
            }
            Err(_) => false,
        }
    }

    /// Limpa o conteúdo de uma subpasta e a remove se ficou vazia (e velha).
    /// Devolve `true` se ela não existe mais.
    fn pasta(&mut self, p: &Path, fundo: u32) -> bool {
        let (aberta, pode_apagar) = match abrir(
            p,
            LISTAR | DELETE | FILE_READ_ATTRIBUTES.0,
            true,
            Some(&self.raiz),
        ) {
            Ok(a) => (a, true),
            Err(Erro::Sumiu) => return true,
            Err(Erro::Negado) => {
                match abrir(p, LISTAR | FILE_READ_ATTRIBUTES.0, true, Some(&self.raiz)) {
                    Ok(a) => (a, false),
                    Err(_) => return false,
                }
            }
            Err(_) => return false,
        };
        // Idade da pasta ANTES de apagar o que tem dentro (que a renova).
        let velha = velho_o_bastante(&aberta.info, self.regras);
        let vazia = self.conteudo(p, fundo);
        if pode_apagar && velha && vazia {
            return apagar_pelo_handle(aberta.h).is_ok();
        }
        false
    }
}
