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
use crate::analise::aberto::{
    abrir, apagar_pelo_handle, instante, soltar_somente_leitura, Aberto, Erro, DELETE, LISTAR,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_READONLY, FILE_READ_ATTRIBUTES,
    FILE_WRITE_ATTRIBUTES,
};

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
