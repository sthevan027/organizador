//! O lado do app: pede ao ajudante uma ação da lista, por código.
//!
//! O app nunca manda caminho, só o código. Se o Windows negar a permissão (ou
//! qualquer coisa falhar), a resposta é `Negado`: o app segue funcionando e os
//! itens que não pedem administrador não mudam.

use super::{caminho_do_ajudante, Acao, Saida};
use crate::analise::limpeza::{dentro, partes, Admin, Negado};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Por que o ajudante não rodou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lancamento {
    /// A pessoa não aceitou o pedido de permissão do Windows.
    Negado,
    /// O Windows não conseguiu abrir o ajudante.
    Falhou,
}

/// Abre o ajudante com administrador e devolve o código de saída dele.
pub trait Lancador: Send + Sync {
    fn rodar_elevado(&self, programa: &Path, acao: &str) -> Result<u32, Lancamento>;
}

/// O `Admin` do app de verdade.
pub struct AdminDoAjudante {
    /// Onde o ajudante deveria estar (ao lado do app).
    ajudante: Option<PathBuf>,
    /// Pastas "Program Files": só um ajudante instalado ali é aceito.
    program_files: Vec<PathBuf>,
    lancador: Arc<dyn Lancador>,
}

impl AdminDoAjudante {
    pub fn novo(
        exe_do_app: &Path,
        program_files: Vec<PathBuf>,
        lancador: Arc<dyn Lancador>,
    ) -> Self {
        Self {
            ajudante: caminho_do_ajudante(exe_do_app),
            program_files,
            lancador,
        }
    }

    /// O caminho do ajudante, se ele existe, é um arquivo e está de fato
    /// dentro de Program Files (que só administrador altera). Assim, num app
    /// rodando de outra pasta, ninguém coloca um programa ali para ganhar
    /// administrador.
    fn ajudante_confiavel(&self) -> Option<PathBuf> {
        let caminho = self.ajudante.as_ref()?;
        let real = std::fs::canonicalize(caminho).ok()?;
        if !real.is_file() {
            return None;
        }
        let pp = partes(&real)?;
        let dentro_de_pf = self.program_files.iter().any(|pf| {
            std::fs::canonicalize(pf)
                .ok()
                .and_then(|r| partes(&r))
                .is_some_and(|b| dentro(&pp, &b, true))
        });
        dentro_de_pf.then_some(real)
    }
}

impl Admin for AdminDoAjudante {
    fn disponivel(&self) -> bool {
        self.ajudante_confiavel().is_some()
    }

    fn executar(&self, codigo: &str) -> Result<u64, Negado> {
        // Só a lista fixa; qualquer outra coisa nem chega a abrir o ajudante.
        let acao = Acao::do_codigo(codigo).ok_or(Negado)?;
        let programa = self.ajudante_confiavel().ok_or(Negado)?;
        let saida = self
            .lancador
            .rodar_elevado(&programa, acao.codigo())
            .map(Saida::do_codigo)
            .map_err(|_| Negado)?;
        saida.bytes().ok_or(Negado)
    }
}
