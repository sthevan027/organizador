//! Histórico das limpezas, guardado em disco.
//!
//! Só vão para o arquivo códigos e números: nenhum nome de arquivo, caminho ou
//! nome de usuário. Ao ler de volta, o `nome` de cada linha é o nome fixo do
//! item de origem (ex.: "Downloads antigos").

use super::itens::nome_do_item;
use crate::contrato::{
    CodigoErro, CodigoItem, Destino, ErroContrato, ErroItem, EstadoOperacao, IdOperacao,
    ItemApagado, ItemPulado, LocalHistorico, MotivoPulo, PaginaHistorico, ResultadoLimpeza,
    ResumoLimpeza,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Quantas limpezas o arquivo guarda. As mais antigas saem primeiro.
const MAX_LIMPEZAS: usize = 1000;
const NOME_ARQUIVO: &str = "historico.json";
const NOME_PASTA: &str = "Organizador";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Apagado {
    codigo: String,
    item_pai: Option<String>,
    destino: Destino,
    arquivos_apagados: u64,
    bytes_liberados: u64,
    bytes_enviados_lixeira: u64,
    #[serde(default)]
    sem_lixeira: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Pulado {
    codigo: String,
    item_pai: Option<String>,
    motivo: MotivoPulo,
    arquivos_pulados: u64,
    bytes_nao_apagados: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ComErro {
    codigo: String,
    item_pai: Option<String>,
    erro: CodigoErro,
    bytes_nao_apagados: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Guardada {
    limpeza_id: String,
    analise_id: String,
    estado: EstadoOperacao,
    iniciada_em: DateTime<Utc>,
    terminada_em: DateTime<Utc>,
    bytes_anunciados: u64,
    bytes_liberados: u64,
    bytes_enviados_lixeira: u64,
    bytes_nao_apagados: u64,
    apagados: Vec<Apagado>,
    pulados: Vec<Pulado>,
    erros: Vec<ComErro>,
}

fn pai(p: &Option<CodigoItem>) -> Option<String> {
    p.as_ref().map(|c| c.0.clone())
}

impl Guardada {
    fn de(r: &ResultadoLimpeza) -> Self {
        Self {
            limpeza_id: r.limpeza_id.0.clone(),
            analise_id: r.analise_id.0.clone(),
            estado: r.estado,
            iniciada_em: r.iniciada_em,
            terminada_em: r.terminada_em,
            bytes_anunciados: r.bytes_anunciados,
            bytes_liberados: r.bytes_liberados,
            bytes_enviados_lixeira: r.bytes_enviados_lixeira,
            bytes_nao_apagados: r.bytes_nao_apagados,
            apagados: r
                .apagados
                .iter()
                .map(|a| Apagado {
                    codigo: a.codigo.0.clone(),
                    item_pai: pai(&a.item_pai),
                    destino: a.destino,
                    arquivos_apagados: a.arquivos_apagados,
                    bytes_liberados: a.bytes_liberados,
                    bytes_enviados_lixeira: a.bytes_enviados_lixeira,
                    sem_lixeira: a.sem_lixeira,
                })
                .collect(),
            pulados: r
                .pulados
                .iter()
                .map(|p| Pulado {
                    codigo: p.codigo.0.clone(),
                    item_pai: pai(&p.item_pai),
                    motivo: p.motivo,
                    arquivos_pulados: p.arquivos_pulados,
                    bytes_nao_apagados: p.bytes_nao_apagados,
                })
                .collect(),
            erros: r
                .erros
                .iter()
                .map(|e| ComErro {
                    codigo: e.codigo.0.clone(),
                    item_pai: pai(&e.item_pai),
                    erro: e.erro,
                    bytes_nao_apagados: e.bytes_nao_apagados,
                })
                .collect(),
        }
    }

    fn resumo(&self) -> ResumoLimpeza {
        ResumoLimpeza {
            limpeza_id: IdOperacao(self.limpeza_id.clone()),
            estado: self.estado,
            iniciada_em: self.iniciada_em,
            terminada_em: self.terminada_em,
            bytes_liberados: self.bytes_liberados,
            bytes_enviados_lixeira: self.bytes_enviados_lixeira,
            itens_apagados: u32::try_from(self.apagados.len()).unwrap_or(u32::MAX),
            itens_pulados: u32::try_from(self.pulados.len()).unwrap_or(u32::MAX),
            itens_com_erro: u32::try_from(self.erros.len()).unwrap_or(u32::MAX),
            itens_sem_lixeira: u32::try_from(
                self.apagados.iter().filter(|a| a.sem_lixeira).count(),
            )
            .unwrap_or(u32::MAX),
        }
    }

    fn para_resultado(&self) -> ResultadoLimpeza {
        // O nome é o do item de origem: o histórico não guarda nome de arquivo.
        let nome = |codigo: &str, item_pai: &Option<String>| -> String {
            let base = item_pai.as_deref().unwrap_or(codigo);
            nome_do_item(base).unwrap_or("Item").to_string()
        };
        let item = |c: &str| CodigoItem(c.to_string());
        ResultadoLimpeza {
            limpeza_id: IdOperacao(self.limpeza_id.clone()),
            analise_id: IdOperacao(self.analise_id.clone()),
            estado: self.estado,
            iniciada_em: self.iniciada_em,
            terminada_em: self.terminada_em,
            bytes_anunciados: self.bytes_anunciados,
            bytes_liberados: self.bytes_liberados,
            bytes_enviados_lixeira: self.bytes_enviados_lixeira,
            bytes_nao_apagados: self.bytes_nao_apagados,
            apagados: self
                .apagados
                .iter()
                .map(|a| ItemApagado {
                    codigo: item(&a.codigo),
                    item_pai: a.item_pai.as_deref().map(item),
                    nome: nome(&a.codigo, &a.item_pai),
                    destino: a.destino,
                    arquivos_apagados: a.arquivos_apagados,
                    bytes_liberados: a.bytes_liberados,
                    bytes_enviados_lixeira: a.bytes_enviados_lixeira,
                    sem_lixeira: a.sem_lixeira,
                })
                .collect(),
            pulados: self
                .pulados
                .iter()
                .map(|p| ItemPulado {
                    codigo: item(&p.codigo),
                    item_pai: p.item_pai.as_deref().map(item),
                    nome: nome(&p.codigo, &p.item_pai),
                    motivo: p.motivo,
                    arquivos_pulados: p.arquivos_pulados,
                    bytes_nao_apagados: p.bytes_nao_apagados,
                })
                .collect(),
            erros: self
                .erros
                .iter()
                .map(|e| ErroItem {
                    codigo: item(&e.codigo),
                    item_pai: e.item_pai.as_deref().map(item),
                    nome: nome(&e.codigo, &e.item_pai),
                    erro: e.erro,
                    bytes_nao_apagados: e.bytes_nao_apagados,
                })
                .collect(),
        }
    }
}

/// Onde o histórico mora: no disco D: quando ele existe, senão na pasta do app.
pub struct Armazenamento {
    /// Raiz do disco D: (ex.: `D:\`). Só vale se a pasta existir na hora.
    raiz_d: PathBuf,
    pasta_do_app: PathBuf,
    escrita: Mutex<()>,
}

impl Armazenamento {
    pub fn novo(raiz_d: PathBuf, pasta_do_app: PathBuf) -> Self {
        Self {
            raiz_d,
            pasta_do_app,
            escrita: Mutex::new(()),
        }
    }

    /// Pasta onde o histórico está agora, e qual das duas é.
    pub fn local(&self) -> (LocalHistorico, PathBuf) {
        if self.raiz_d.is_dir() {
            (LocalHistorico::D, self.raiz_d.join(NOME_PASTA))
        } else {
            (LocalHistorico::PastaDoApp, self.pasta_do_app.clone())
        }
    }

    fn travar(&self) -> MutexGuard<'_, ()> {
        self.escrita.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ler(pasta: &Path) -> Result<Vec<Guardada>, CodigoErro> {
        match fs::read(pasta.join(NOME_ARQUIVO)) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|_| CodigoErro::HistoricoIndisponivel)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(_) => Err(CodigoErro::HistoricoIndisponivel),
        }
    }

    /// Acrescenta uma limpeza. Devolve onde gravou. Erro aqui nunca deve
    /// impedir nem desfazer a limpeza: quem chama só registra o código.
    pub fn gravar(&self, r: &ResultadoLimpeza) -> Result<LocalHistorico, CodigoErro> {
        let _g = self.travar();
        let (local, pasta) = self.local();
        fs::create_dir_all(&pasta).map_err(|_| CodigoErro::HistoricoIndisponivel)?;
        let arquivo = pasta.join(NOME_ARQUIVO);
        let mut lista = match Self::ler(&pasta) {
            Ok(l) => l,
            Err(_) => {
                // Arquivo ilegível: guarda de lado e recomeça, sem perder o que sobrou.
                let _ = fs::rename(&arquivo, pasta.join("historico.corrompido.json"));
                Vec::new()
            }
        };
        lista.push(Guardada::de(r));
        if lista.len() > MAX_LIMPEZAS {
            let sobra = lista.len() - MAX_LIMPEZAS;
            lista.drain(..sobra);
        }
        let texto = serde_json::to_vec(&lista).map_err(|_| CodigoErro::HistoricoIndisponivel)?;
        let provisorio = pasta.join(format!("historico.json.{}.tmp", std::process::id()));
        fs::write(&provisorio, texto).map_err(|_| CodigoErro::HistoricoIndisponivel)?;
        fs::rename(&provisorio, &arquivo).map_err(|_| CodigoErro::HistoricoIndisponivel)?;
        Ok(local)
    }

    /// Uma página do histórico; a página 1 é a mais recente.
    pub fn pagina(&self, pagina: u32, por_pagina: u32) -> Result<PaginaHistorico, ErroContrato> {
        let (local, pasta) = self.local();
        let lista = {
            let _g = self.travar();
            Self::ler(&pasta).map_err(ErroContrato::novo)?
        };
        let total = lista.len() as u64;
        let total_paginas =
            u32::try_from(total.div_ceil(u64::from(por_pagina))).unwrap_or(u32::MAX);
        if pagina > total_paginas.max(1) {
            return Err(ErroContrato::novo(CodigoErro::PaginaInvalida));
        }
        let pular = (pagina as usize - 1) * por_pagina as usize;
        let limpezas = lista
            .iter()
            .rev()
            .skip(pular)
            .take(por_pagina as usize)
            .map(Guardada::resumo)
            .collect();
        Ok(PaginaHistorico {
            pagina,
            por_pagina,
            total,
            total_paginas,
            local,
            limpezas,
        })
    }

    /// Os detalhes de uma limpeza guardada, ou `None` se não existe.
    pub fn buscar(&self, id: &IdOperacao) -> Result<Option<ResultadoLimpeza>, CodigoErro> {
        let (_, pasta) = self.local();
        let lista = {
            let _g = self.travar();
            Self::ler(&pasta)?
        };
        Ok(lista
            .iter()
            .find(|g| g.limpeza_id == id.0)
            .map(Guardada::para_resultado))
    }
}
