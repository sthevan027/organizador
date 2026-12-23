//! Contrato entre a tela (React) e o motor (Rust).
//!
//! Fonte da verdade em texto: `docs/contrato.md`. O espelho em TypeScript fica
//! em `src/contrato.ts`; os dois lados são checados contra os mesmos exemplos
//! em `contrato/exemplos/*.json`.
//!
//! Regras que valem para tudo aqui:
//! - A tela manda só **códigos**, nunca caminhos. O único campo com caminho é
//!   [`SubItem::caminho_exibicao`], que vai do motor para a tela só para
//!   exibição; nenhum pedido da tela carrega caminho.
//! - O motor manda **códigos**, não frases: erros, bloqueios, motivos de
//!   listagem e de pulo. A tela traduz para português.
//! - Datas são texto RFC 3339 em UTC (`2026-12-21T12:00:00Z`).
//! - Tamanhos são bytes inteiros sem sinal (cabem com folga no `number` do JS).
//! - Nomes de campos e valores de enum são `snake_case`, em português.
//! - Este módulo não apaga nada. Ele só descreve o contrato e valida pedidos.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

/// Quanto tempo uma análise pode ser usada para limpar.
pub const VALIDADE_ANALISE_MINUTOS: i64 = 30;
/// Tamanho de página do histórico quando a tela não pede um.
pub const POR_PAGINA_PADRAO: u32 = 20;
/// Maior página aceita no histórico.
pub const POR_PAGINA_MAXIMO: u32 = 100;
/// Evento de progresso da análise (payload: [`ProgressoAnalise`]).
pub const EVENTO_PROGRESSO_ANALISE: &str = "analise:progresso";
/// Evento sem payload: o app já estava aberto e a pessoa clicou no aviso semanal.
/// A tela só vai para a análise (nunca para a confirmação, nada pré-marcado) e,
/// se houver limpeza rodando, não a interrompe.
pub const EVENTO_ABERTO_PELO_AVISO: &str = "aberto_pelo_aviso";
/// Evento de progresso da limpeza (payload: [`ProgressoLimpeza`]).
pub const EVENTO_PROGRESSO_LIMPEZA: &str = "limpeza:progresso";

// ---------------------------------------------------------------------------
// Identificadores
// ---------------------------------------------------------------------------

/// Identificador de uma análise, de uma limpeza ou de qualquer operação.
/// Texto opaco para a tela (o motor usa UUID v4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdOperacao(pub String);

/// Código estável de um item da lista fixa (ex.: `cache_npm`) ou de um
/// sub-item achado na análise (ex.: `downloads_antigos_01`). Só letras
/// minúsculas, números e `_`, de 1 a 64 caracteres. Opaco para a tela.
/// Único dentro de uma análise: nenhum item e nenhum sub-item repetem código.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CodigoItem(pub String);

impl CodigoItem {
    pub fn eh_valido(&self) -> bool {
        let t = &self.0;
        !t.is_empty()
            && t.len() <= 64
            && t.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    }
}

// ---------------------------------------------------------------------------
// Análise
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grupo {
    /// Vem marcado. Pode ser limpo sem pensar muito.
    Seguro,
    /// Nunca vem marcado. A pessoa escolhe.
    VoceDecide,
    /// Só informa. Não pode ser limpo pelo app.
    SoParaSaber,
}

/// Para onde vai o que foi limpo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Destino {
    /// Vai para a Lixeira. Dá para recuperar, mas o espaço só volta quando a
    /// Lixeira for esvaziada.
    Lixeira,
    /// Apagado de vez. Libera o espaço na hora e não tem volta.
    Definitivo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoItem {
    /// Pode ser marcado.
    Disponivel,
    /// Tem `bloqueio`. A caixa fica desativada.
    Bloqueado,
    /// Pode ser marcado, mas o Windows vai pedir permissão de administrador.
    PrecisaAdmin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoBloqueio {
    NavegadorAberto,
    ProgramaEmUso,
    SemPermissao,
    AdminNegado,
}

/// Motivo pelo qual um item (ou sub-item) não pode ser limpo agora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bloqueio {
    pub codigo: CodigoBloqueio,
}

/// Por que o item entrou na lista. A tela traduz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotivoListagem {
    #[serde(rename = "mais_de_7_dias")]
    MaisDe7Dias,
    #[serde(rename = "mais_de_30_dias")]
    MaisDe30Dias,
    #[serde(rename = "sem_uso_ha_90_dias")]
    SemUsoHa90Dias,
    #[serde(rename = "projeto_parado_ha_60_dias")]
    ProjetoParadoHa60Dias,
    /// Possíveis restos de programas: pasta de configuração sem programa instalado.
    /// Fica de fora a pasta que está no PATH, que contém uma do PATH ou que tem
    /// executável ou script dentro.
    ProgramaNaoEncontrado,
    /// Pasta de compilação ao lado de um arquivo de projeto e ignorada pelo Git.
    PastaDeCompilacao,
    CacheRefeitoSozinho,
    MaiorProgramaInstalado,
    PastaGrande,
}

/// Ação fixa que um item "só para saber" oferece. Lista fechada: o motor não
/// executa nada fora dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AcaoItem {
    /// Abre a tela de desinstalar programas do Windows.
    AbrirDesinstalar,
}

/// Arquivo ou pasta que a pessoa pode escolher um a um (downloads, restos de
/// programas, pastas de compilação, `node_modules`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubItem {
    /// Único na análise. É este código que a tela manda em `limpar`.
    pub codigo: CodigoItem,
    /// Nome para mostrar (nome do arquivo ou da pasta).
    pub nome: String,
    /// Caminho **só para exibição**. A tela nunca o devolve ao motor.
    pub caminho_exibicao: Option<String>,
    pub tamanho_bytes: u64,
    pub tamanho_estimado: bool,
    pub quantidade_arquivos: u64,
    /// Bloqueio próprio do sub-item (ex.: um programa usando essa pasta).
    pub bloqueio: Option<Bloqueio>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub codigo: CodigoItem,
    pub nome: String,
    /// O que é, em uma ou duas frases, e o que acontece se for limpo. Texto
    /// padrão; a tela pode trocar pelo seu próprio texto a partir do `codigo`.
    pub explicacao: String,
    /// Por que o item entrou na lista. Obrigatório para restos de programas;
    /// nos outros pode ser `null`.
    pub motivo_listagem: Option<MotivoListagem>,
    pub grupo: Grupo,
    /// Derivado de `bloqueio` e `precisa_admin`; o motor sempre o preenche.
    pub estado: EstadoItem,
    /// Para onde vai o que for limpo. `null` só no grupo `so_para_saber`.
    pub destino: Option<Destino>,
    pub tamanho_bytes: u64,
    /// `true` quando o tamanho é uma estimativa e não uma soma medida.
    pub tamanho_estimado: bool,
    pub quantidade_arquivos: u64,
    pub precisa_admin: bool,
    /// Só itens do grupo `seguro`, sem bloqueio e sem sub-itens vêm marcados.
    pub vem_marcado: bool,
    /// Preenchido quando o item não pode ser limpo agora.
    pub bloqueio: Option<Bloqueio>,
    /// Ação fixa do item. Só existe em itens `so_para_saber`.
    pub acao: Option<AcaoItem>,
    /// Última vez aberto, segundo o Windows. `null` quando não há data.
    pub ultimo_uso: Option<DateTime<Utc>>,
    /// `false` quando a data não é confiável: a tela não a afirma como fato.
    pub ultimo_uso_confiavel: bool,
    /// Quando não está vazia, a pessoa escolhe os sub-itens um a um e o código
    /// do item **não** vale em `limpar`. `tamanho_bytes` e
    /// `quantidade_arquivos` são a soma dos sub-itens.
    pub sub_itens: Vec<SubItem>,
}

impl Item {
    /// Regras que todo item produzido pelo motor precisa cumprir.
    pub fn invariantes_ok(&self) -> bool {
        let estado_certo = match self.estado {
            EstadoItem::Bloqueado => self.bloqueio.is_some(),
            EstadoItem::PrecisaAdmin => self.bloqueio.is_none() && self.precisa_admin,
            EstadoItem::Disponivel => self.bloqueio.is_none() && !self.precisa_admin,
        };
        let soma_ok = self.sub_itens.is_empty()
            || (self.tamanho_bytes == self.sub_itens.iter().map(|s| s.tamanho_bytes).sum::<u64>()
                && self.quantidade_arquivos
                    == self
                        .sub_itens
                        .iter()
                        .map(|s| s.quantidade_arquivos)
                        .sum::<u64>());
        self.codigo.eh_valido()
            && estado_certo
            && soma_ok
            && (!self.vem_marcado
                || (self.grupo == Grupo::Seguro
                    && self.bloqueio.is_none()
                    && self.sub_itens.is_empty()))
            && (self.destino.is_none() == (self.grupo == Grupo::SoParaSaber))
            && (self.acao.is_none() || self.grupo == Grupo::SoParaSaber)
            && (self.ultimo_uso.is_some() || !self.ultimo_uso_confiavel)
            && (self.grupo != Grupo::SoParaSaber || self.sub_itens.is_empty())
            && self
                .sub_itens
                .iter()
                .all(|s| s.codigo.eh_valido() && s.codigo != self.codigo)
    }
}

/// O que `limpar` enxerga: um item sem sub-itens, ou um sub-item.
#[derive(Debug, Clone, Copy)]
pub struct Unidade<'a> {
    pub item: &'a Item,
    pub sub: Option<&'a SubItem>,
}

impl Unidade<'_> {
    pub fn tamanho_bytes(&self) -> u64 {
        self.sub
            .map_or(self.item.tamanho_bytes, |s| s.tamanho_bytes)
    }
    pub fn tamanho_estimado(&self) -> bool {
        self.sub
            .map_or(self.item.tamanho_estimado, |s| s.tamanho_estimado)
    }
    /// Bloqueio do sub-item; se não tiver, o do item.
    pub fn bloqueio(&self) -> Option<&Bloqueio> {
        self.sub
            .and_then(|s| s.bloqueio.as_ref())
            .or(self.item.bloqueio.as_ref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Analise {
    pub analise_id: IdOperacao,
    pub criada_em: DateTime<Utc>,
    /// `criada_em` + [`VALIDADE_ANALISE_MINUTOS`]. Depois disso, `limpar` recusa.
    pub valida_ate: DateTime<Utc>,
    pub itens: Vec<Item>,
}

impl Analise {
    pub fn expirou(&self, agora: DateTime<Utc>) -> bool {
        agora >= self.valida_ate
    }

    pub fn item(&self, codigo: &CodigoItem) -> Option<&Item> {
        self.itens.iter().find(|i| &i.codigo == codigo)
    }

    /// Acha um item sem sub-itens ou um sub-item pelo código.
    pub fn unidade(&self, codigo: &CodigoItem) -> Option<Unidade<'_>> {
        self.itens.iter().find_map(|item| {
            if &item.codigo == codigo {
                Some(Unidade { item, sub: None })
            } else {
                item.sub_itens
                    .iter()
                    .find(|s| &s.codigo == codigo)
                    .map(|s| Unidade { item, sub: Some(s) })
            }
        })
    }

    /// Calcula `valida_ate` a partir de `criada_em`.
    pub fn validade_a_partir_de(criada_em: DateTime<Utc>) -> DateTime<Utc> {
        criada_em + Duration::minutes(VALIDADE_ANALISE_MINUTOS)
    }

    /// Todo item cumpre as regras e nenhum código se repete na análise.
    pub fn invariantes_ok(&self) -> bool {
        let mut codigos: Vec<&CodigoItem> = Vec::new();
        for item in &self.itens {
            codigos.push(&item.codigo);
            codigos.extend(item.sub_itens.iter().map(|s| &s.codigo));
        }
        let total = codigos.len();
        codigos.sort_by(|a, b| a.0.cmp(&b.0));
        codigos.dedup();
        codigos.len() == total
            && self.valida_ate == Self::validade_a_partir_de(self.criada_em)
            && self.itens.iter().all(Item::invariantes_ok)
    }
}

// ---------------------------------------------------------------------------
// Operações: progresso e cancelamento
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoOperacao {
    Analise,
    Limpeza,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoOperacao {
    EmAndamento,
    /// O cancelamento foi pedido e o motor ainda está parando.
    Cancelando,
    Concluida,
    Cancelada,
    Falhou,
}

impl EstadoOperacao {
    pub fn eh_final(self) -> bool {
        matches!(self, Self::Concluida | Self::Cancelada | Self::Falhou)
    }
}

/// Payload do evento [`EVENTO_PROGRESSO_ANALISE`]. No máximo 10 por segundo.
/// O último evento tem um estado final. `operacao_id` é o `analise_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressoAnalise {
    pub operacao_id: IdOperacao,
    pub estado: EstadoOperacao,
    /// Item sendo analisado agora.
    pub item_atual: Option<CodigoItem>,
    pub itens_concluidos: u32,
    /// `null` quando o motor ainda não sabe o total: a tela mostra barra
    /// indeterminada.
    pub itens_total: Option<u32>,
    /// Quanto já foi achado até agora, somando os itens analisados.
    pub bytes_encontrados: u64,
    /// Só quando `estado` é `falhou`.
    pub erro: Option<CodigoErro>,
}

/// Payload do evento [`EVENTO_PROGRESSO_LIMPEZA`]. No máximo 10 por segundo.
/// O último evento tem um estado final. `operacao_id` é o `limpeza_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressoLimpeza {
    pub operacao_id: IdOperacao,
    /// `cancelando` enquanto o motor para; depois `cancelada`.
    pub estado: EstadoOperacao,
    /// Código do item ou do sub-item sendo limpo agora.
    pub item_atual: Option<CodigoItem>,
    pub itens_concluidos: u32,
    pub itens_total: Option<u32>,
    /// Espaço liberado de verdade até agora.
    pub bytes_liberados: u64,
    /// Bytes movidos para a Lixeira até agora (não liberam espaço).
    pub bytes_enviados_lixeira: u64,
    /// Só quando `estado` é `falhou`.
    pub erro: Option<CodigoErro>,
}

/// Operação que ainda não terminou. A tela usa para retomar depois de recarregar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperacaoAtual {
    pub operacao_id: IdOperacao,
    pub tipo: TipoOperacao,
    /// `em_andamento` ou `cancelando`.
    pub estado: EstadoOperacao,
    /// Análise a que a operação se refere. Na análise é igual a `operacao_id`.
    /// Na limpeza é a análise usada. Com ela a tela recupera os nomes dos
    /// itens depois de recarregar.
    pub analise_id: IdOperacao,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaCancelar {
    pub operacao_id: IdOperacao,
    /// `cancelando` se o motor ainda está parando; o estado final chega pelo
    /// evento de progresso. Se a operação já tinha acabado, devolve o estado
    /// em que ela acabou.
    pub estado: EstadoOperacao,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaIniciarAnalise {
    pub analise_id: IdOperacao,
}

// ---------------------------------------------------------------------------
// Ações dos itens
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoAcaoItem {
    pub analise_id: IdOperacao,
    pub codigo: CodigoItem,
    pub acao: AcaoItem,
}

// ---------------------------------------------------------------------------
// Limpeza
// ---------------------------------------------------------------------------

/// A confirmação que a pessoa deu depois de ver a lista e o tamanho.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Confirmacao {
    pub confirmado: bool,
    /// `bytes_total` que a tela mostrou na confirmação. O motor recalcula; se
    /// não bater, recusa (`confirmacao_divergente`).
    pub bytes_exibidos: u64,
}

/// `codigos` são unidades de limpeza: itens sem sub-itens ou sub-itens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoLimpeza {
    pub analise_id: IdOperacao,
    /// [`PreviaLimpeza::previa_id`] da tela que a pessoa confirmou. Vale uma vez.
    #[serde(default)]
    pub previa_id: IdOperacao,
    pub codigos: Vec<CodigoItem>,
    pub confirmacao: Confirmacao,
}

/// Pedido da tela de confirmação. Não apaga nada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoPrevia {
    pub analise_id: IdOperacao,
    pub codigos: Vec<CodigoItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemPrevia {
    pub codigo: CodigoItem,
    /// Item de origem quando `codigo` é de um sub-item.
    pub item_pai: Option<CodigoItem>,
    pub nome: String,
    pub destino: Destino,
    pub tamanho_bytes: u64,
    /// `true` quando `tamanho_bytes` é uma estimativa (igual ao da análise).
    pub tamanho_estimado: bool,
    pub precisa_admin: bool,
    /// Preenchido quando o motor conferiu de novo agora e vai pular o item.
    pub sera_pulado: Option<MotivoPulo>,
}

/// O que a tela de confirmação mostra. Os totais vêm do motor; a tela não soma.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviaLimpeza {
    pub analise_id: IdOperacao,
    /// Novo a cada chamada. Vai em [`PedidoLimpeza::previa_id`].
    pub previa_id: IdOperacao,
    /// Soma só do que NÃO será pulado. É o valor de `confirmacao.bytes_exibidos`.
    /// A tela manda em `limpar` só os códigos sem `sera_pulado`.
    pub bytes_total: u64,
    /// Parte de `bytes_total` que vai para a Lixeira.
    pub bytes_para_lixeira: u64,
    /// Parte de `bytes_total` apagada de vez.
    pub bytes_definitivos: u64,
    /// Soma dos itens com `sera_pulado`. Fica fora de `bytes_total`.
    pub bytes_pulados: u64,
    pub itens: Vec<ItemPrevia>,
    /// Itens que o ajudante com administrador vai tentar.
    pub com_admin: Vec<CodigoItem>,
}

impl PreviaLimpeza {
    /// Os totais batem com as linhas: o que será pulado fica fora de
    /// `bytes_total` e só entra em `bytes_pulados`.
    pub fn invariantes_ok(&self) -> bool {
        let soma = |lixeira: Option<bool>, pulado: bool| -> u64 {
            self.itens
                .iter()
                .filter(|i| i.sera_pulado.is_some() == pulado)
                .filter(|i| lixeira.is_none_or(|l| (i.destino == Destino::Lixeira) == l))
                .map(|i| i.tamanho_bytes)
                .sum()
        };
        self.bytes_total == self.bytes_para_lixeira + self.bytes_definitivos
            && self.bytes_para_lixeira == soma(Some(true), false)
            && self.bytes_definitivos == soma(Some(false), false)
            && self.bytes_pulados == soma(None, true)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RespostaLimpar {
    pub limpeza_id: IdOperacao,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotivoPulo {
    EmUso,
    Recente,
    /// O item apontava para fora da lista fixa (atalho de pasta).
    AtalhoParaFora,
    /// O local mudou entre a análise e a limpeza.
    MudouDesdeAnalise,
    SemPermissao,
    AdminNegado,
    /// O passo com administrador começou e não deu para confirmar o fim.
    /// Os bytes não contam como liberados.
    ResultadoIncerto,
    NavegadorAberto,
    /// A pessoa cancelou antes de chegar neste item.
    Cancelado,
    /// Pasta de compilação sem arquivo de projeto ao lado, ou não ignorada pelo Git.
    NaoEhDeProjeto,
    /// O item sumiu entre a análise e a limpeza (alguém já apagou). Não é erro.
    JaNaoExiste,
    /// O Windows não aceitou mandar para a Lixeira (ex.: caminho longo demais
    /// ou item grande demais). O item ficou onde estava; nada foi apagado.
    LixeiraRecusou,
    /// O item é maior que a Lixeira do volume (ou não deu para ler a
    /// capacidade). Não foi enviado: ficou onde estava.
    NaoCabeNaLixeira,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
/// O mesmo `codigo` pode aparecer aqui e em `pulados` (item limpo em parte).
/// Esta lista conta o que saiu; `pulados` conta o que ficou, com o motivo.
/// Arquivo que já não existia não é erro e não soma bytes.
pub struct ItemApagado {
    pub codigo: CodigoItem,
    pub item_pai: Option<CodigoItem>,
    /// Nome para mostrar. Na resposta de uma limpeza recém-feita (em memória)
    /// é o nome real do arquivo ou da pasta. No histórico gravado em disco só
    /// vão `codigo` e `item_pai`; ao ler de volta, `nome` traz o nome do item
    /// pai (ex.: "Downloads antigos"). Nenhum nome real de arquivo fica em log
    /// nem em histórico.
    pub nome: String,
    pub destino: Destino,
    pub arquivos_apagados: u64,
    /// Soma do tamanho do que foi apagado (não é medido no disco). Fica em 0
    /// quando o destino é a Lixeira.
    pub bytes_liberados: u64,
    /// Bytes movidos para a Lixeira. Fica em 0 quando o destino é `definitivo`.
    pub bytes_enviados_lixeira: u64,
    /// `true` só quando o plano era a Lixeira e o item sumiu sem chegar lá (o
    /// Windows o apagou de vez). Exige `destino` `definitivo`; os bytes entram
    /// em `bytes_liberados`, porque o espaço foi mesmo liberado.
    #[serde(default)]
    pub sem_lixeira: bool,
}

impl ItemApagado {
    pub fn invariantes_ok(&self) -> bool {
        (!self.sem_lixeira || self.destino == Destino::Definitivo)
            && match self.destino {
                Destino::Lixeira => self.bytes_liberados == 0,
                Destino::Definitivo => self.bytes_enviados_lixeira == 0,
            }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemPulado {
    pub codigo: CodigoItem,
    pub item_pai: Option<CodigoItem>,
    /// Nome para mostrar. Na resposta de uma limpeza recém-feita (em memória)
    /// é o nome real do arquivo ou da pasta. No histórico gravado em disco só
    /// vão `codigo` e `item_pai`; ao ler de volta, `nome` traz o nome do item
    /// pai (ex.: "Downloads antigos"). Nenhum nome real de arquivo fica em log
    /// nem em histórico.
    pub nome: String,
    pub motivo: MotivoPulo,
    pub arquivos_pulados: u64,
    /// Tamanho do que ficou. Em item limpo em parte, só a parte que ficou.
    pub bytes_nao_apagados: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErroItem {
    pub codigo: CodigoItem,
    pub item_pai: Option<CodigoItem>,
    /// Nome para mostrar. Na resposta de uma limpeza recém-feita (em memória)
    /// é o nome real do arquivo ou da pasta. No histórico gravado em disco só
    /// vão `codigo` e `item_pai`; ao ler de volta, `nome` traz o nome do item
    /// pai (ex.: "Downloads antigos"). Nenhum nome real de arquivo fica em log
    /// nem em histórico.
    pub nome: String,
    /// Código do erro. Nunca há texto livre nem caminho de arquivo.
    pub erro: CodigoErro,
    /// Tamanho do que ficou por causa do erro.
    pub bytes_nao_apagados: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultadoLimpeza {
    pub limpeza_id: IdOperacao,
    pub analise_id: IdOperacao,
    /// Sempre um estado final. `cancelada` traz o que foi feito até ali.
    pub estado: EstadoOperacao,
    pub iniciada_em: DateTime<Utc>,
    pub terminada_em: DateTime<Utc>,
    /// Soma dos tamanhos dos itens pedidos (os que a prévia não pulava),
    /// segundo a análise.
    pub bytes_anunciados: u64,
    /// Soma do que foi liberado de verdade.
    pub bytes_liberados: u64,
    /// Soma do que foi movido para a Lixeira (não liberou espaço).
    pub bytes_enviados_lixeira: u64,
    /// Soma de `bytes_nao_apagados` de `pulados` e de `erros`. Arquivo que já
    /// não existia não entra em nenhuma soma.
    pub bytes_nao_apagados: u64,
    pub apagados: Vec<ItemApagado>,
    pub pulados: Vec<ItemPulado>,
    pub erros: Vec<ErroItem>,
}

impl ResultadoLimpeza {
    /// Os totais batem com as listas e cada item cumpre o seu destino.
    pub fn invariantes_ok(&self) -> bool {
        self.estado.eh_final()
            && self.bytes_liberados == self.apagados.iter().map(|a| a.bytes_liberados).sum::<u64>()
            && self.bytes_enviados_lixeira
                == self
                    .apagados
                    .iter()
                    .map(|a| a.bytes_enviados_lixeira)
                    .sum::<u64>()
            && self.apagados.iter().all(ItemApagado::invariantes_ok)
            && self.bytes_nao_apagados
                == self
                    .pulados
                    .iter()
                    .map(|p| p.bytes_nao_apagados)
                    .sum::<u64>()
                    + self.erros.iter().map(|e| e.bytes_nao_apagados).sum::<u64>()
    }
}

// ---------------------------------------------------------------------------
// Histórico
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoHistorico {
    /// Começa em 1. A página 1 é a mais recente.
    pub pagina: u32,
    /// `null` usa [`POR_PAGINA_PADRAO`]. Máximo [`POR_PAGINA_MAXIMO`].
    pub por_pagina: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumoLimpeza {
    /// Serve também para pedir os detalhes em `resultado_limpeza`.
    pub limpeza_id: IdOperacao,
    pub estado: EstadoOperacao,
    pub iniciada_em: DateTime<Utc>,
    pub terminada_em: DateTime<Utc>,
    pub bytes_liberados: u64,
    pub bytes_enviados_lixeira: u64,
    pub itens_apagados: u32,
    pub itens_pulados: u32,
    pub itens_com_erro: u32,
    /// Quantos itens apagados saíram sem passar pela Lixeira (`sem_lixeira`).
    #[serde(default)]
    pub itens_sem_lixeira: u32,
}

/// Onde o histórico está guardado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalHistorico {
    /// No disco D:.
    D,
    /// Na pasta do app, porque não há outro disco.
    PastaDoApp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaginaHistorico {
    pub pagina: u32,
    pub por_pagina: u32,
    /// Total de limpezas guardadas (todas as páginas).
    pub total: u64,
    pub total_paginas: u32,
    pub local: LocalHistorico,
    pub limpezas: Vec<ResumoLimpeza>,
}

// ---------------------------------------------------------------------------
// Aviso semanal
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiaSemana {
    Segunda,
    Terca,
    Quarta,
    Quinta,
    Sexta,
    Sabado,
    Domingo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigAvisoSemanal {
    pub ligado: bool,
    pub dia: DiaSemana,
    /// 0 a 23, no horário local do computador.
    pub hora: u8,
    /// 0 a 59.
    pub minuto: u8,
}

/// Resultado da última vez que o aviso rodou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UltimoAviso {
    pub executado_em: DateTime<Utc>,
    /// `concluida` ou `falhou`.
    pub estado: EstadoOperacao,
    /// Quanto o aviso achou para revisar.
    pub bytes_encontrados: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoAvisoSemanal {
    pub config: ConfigAvisoSemanal,
    /// `true` quando o agendamento do Windows existe de verdade. Se
    /// `config.ligado` for `true` e isto for `false`, o agendamento falhou ou
    /// foi removido.
    pub agendamento_ativo: bool,
    /// Próxima vez que o aviso roda. `null` quando está desligado.
    pub proxima_execucao: Option<DateTime<Utc>>,
    pub ultimo_resultado: Option<UltimoAviso>,
}

// ---------------------------------------------------------------------------
// Erros
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodigoErro {
    AnaliseNaoEncontrada,
    /// Passou de 30 minutos: analisar de novo.
    AnaliseExpirada,
    /// A análise ainda não terminou.
    AnaliseEmAndamento,
    /// Cada análise serve para uma única limpeza.
    AnaliseJaUsada,
    /// `previa_id` que não é o da última prévia desta análise, ou itens diferentes dos dela.
    PreviaInvalida,
    OperacaoNaoEncontrada,
    /// A operação foi cancelada e não deixou resultado para esse pedido.
    OperacaoCancelada,
    /// Só uma operação por vez (inclui duas limpezas juntas).
    JaExisteOperacaoEmAndamento,
    /// Pediu o resultado de uma limpeza que ainda não terminou.
    LimpezaEmAndamento,
    NenhumItemSelecionado,
    ConfirmacaoAusente,
    ConfirmacaoDivergente,
    /// Código que não está na análise nem na lista fixa.
    ItemDesconhecido,
    /// Item do grupo `so_para_saber`.
    ItemNaoLimpavel,
    /// O item tem sub-itens: mande os códigos dos sub-itens.
    ItemTemSubItens,
    ItemBloqueado,
    /// A ação não existe nesse item.
    AcaoNaoPermitida,
    AdminNegado,
    /// A ação com administrador começou e não dá para confirmar o resultado.
    ResultadoIncerto,
    SemPermissao,
    /// O disco ou a pasta pedida não está disponível (ex.: D: ausente).
    DiscoAusente,
    HistoricoIndisponivel,
    PaginaInvalida,
    ConfiguracaoInvalida,
    AgendamentoFalhou,
    /// Atualização recusada: há análise, limpeza ou religar em andamento.
    AtualizacaoBloqueadaPorOperacao,
    AtualizacaoEmAndamento,
    /// Não há versão maior, ou não deu para consultar ou baixar.
    AtualizacaoIndisponivel,
    /// O arquivo baixado não passou nas conferências: nada foi executado.
    AtualizacaoRecusada,
    /// Comando existe no contrato, mas o motor ainda não o implementa.
    NaoImplementado,
    Interno,
}

/// Erro devolvido por qualquer comando. Só códigos: nunca texto livre nem
/// caminho de arquivo. A tela traduz o código.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErroContrato {
    pub codigo: CodigoErro,
    /// Código do item envolvido, quando houver.
    pub item: Option<CodigoItem>,
}

impl ErroContrato {
    pub fn novo(codigo: CodigoErro) -> Self {
        Self { codigo, item: None }
    }

    pub fn com_item(codigo: CodigoErro, item: &CodigoItem) -> Self {
        Self {
            codigo,
            item: Some(item.clone()),
        }
    }
}

// ---------------------------------------------------------------------------
// Atualização do app
// ---------------------------------------------------------------------------

pub const EVENTO_PROGRESSO_ATUALIZACAO: &str = "progresso_atualizacao";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SituacaoAtualizacao {
    EmDia,
    Disponivel,
    Erro,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstadoAtualizacao {
    pub situacao: SituacaoAtualizacao,
    pub versao_atual: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub versao_nova: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub novidades: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressoAtualizacao {
    pub baixado: u64,
    pub total: Option<u64>,
}

// ---------------------------------------------------------------------------
// Validação de pedidos (sem efeito colateral)
// ---------------------------------------------------------------------------

/// Total, em bytes, das unidades pedidas. Cada código conta uma vez; código
/// que não está na análise não conta.
pub fn total_selecionado(analise: &Analise, codigos: &[CodigoItem]) -> u64 {
    let mut vistos: Vec<&CodigoItem> = Vec::new();
    let mut total: u64 = 0;
    for codigo in codigos {
        if vistos.contains(&codigo) {
            continue;
        }
        vistos.push(codigo);
        if let Some(u) = analise.unidade(codigo) {
            total = total.saturating_add(u.tamanho_bytes());
        }
    }
    total
}

/// Confere os códigos pedidos contra a análise, sem olhar confirmação nem
/// validade. Vale para `limpar` e para `previa_limpeza`.
pub fn validar_codigos(analise: &Analise, codigos: &[CodigoItem]) -> Result<(), ErroContrato> {
    if codigos.is_empty() {
        return Err(ErroContrato::novo(CodigoErro::NenhumItemSelecionado));
    }
    for codigo in codigos {
        let Some(u) = analise.unidade(codigo) else {
            return Err(ErroContrato::com_item(CodigoErro::ItemDesconhecido, codigo));
        };
        if u.item.grupo == Grupo::SoParaSaber {
            return Err(ErroContrato::com_item(CodigoErro::ItemNaoLimpavel, codigo));
        }
        if u.sub.is_none() && !u.item.sub_itens.is_empty() {
            return Err(ErroContrato::com_item(CodigoErro::ItemTemSubItens, codigo));
        }
        if u.bloqueio().is_some() {
            return Err(ErroContrato::com_item(CodigoErro::ItemBloqueado, codigo));
        }
    }
    Ok(())
}

fn validar_analise_para_uso(
    analise: &Analise,
    analise_id: &IdOperacao,
    agora: DateTime<Utc>,
) -> Result<(), ErroContrato> {
    if &analise.analise_id != analise_id {
        return Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada));
    }
    if analise.expirou(agora) {
        return Err(ErroContrato::novo(CodigoErro::AnaliseExpirada));
    }
    Ok(())
}

/// Confere um pedido de limpeza contra a análise. O motor chama isto antes de
/// qualquer coisa; ele só segue se devolver `Ok`. Não toca em arquivos.
pub fn validar_pedido_limpeza(
    analise: &Analise,
    pedido: &PedidoLimpeza,
    agora: DateTime<Utc>,
) -> Result<(), ErroContrato> {
    if pedido.codigos.is_empty() {
        return Err(ErroContrato::novo(CodigoErro::NenhumItemSelecionado));
    }
    if !pedido.confirmacao.confirmado {
        return Err(ErroContrato::novo(CodigoErro::ConfirmacaoAusente));
    }
    validar_analise_para_uso(analise, &pedido.analise_id, agora)?;
    validar_codigos(analise, &pedido.codigos)?;
    if total_selecionado(analise, &pedido.codigos) != pedido.confirmacao.bytes_exibidos {
        return Err(ErroContrato::novo(CodigoErro::ConfirmacaoDivergente));
    }
    Ok(())
}

/// Confere um pedido de prévia da confirmação.
pub fn validar_pedido_previa(
    analise: &Analise,
    pedido: &PedidoPrevia,
    agora: DateTime<Utc>,
) -> Result<(), ErroContrato> {
    validar_analise_para_uso(analise, &pedido.analise_id, agora)?;
    validar_codigos(analise, &pedido.codigos)
}

/// Confere o pedido de uma ação de item. A ação precisa estar na lista fixa do
/// próprio item; não depende de a análise ainda valer.
pub fn validar_acao_item(analise: &Analise, pedido: &PedidoAcaoItem) -> Result<(), ErroContrato> {
    if analise.analise_id != pedido.analise_id {
        return Err(ErroContrato::novo(CodigoErro::AnaliseNaoEncontrada));
    }
    let Some(item) = analise.item(&pedido.codigo) else {
        return Err(ErroContrato::com_item(
            CodigoErro::ItemDesconhecido,
            &pedido.codigo,
        ));
    };
    if item.acao != Some(pedido.acao) {
        return Err(ErroContrato::com_item(
            CodigoErro::AcaoNaoPermitida,
            &pedido.codigo,
        ));
    }
    Ok(())
}

/// Confere o pedido de página do histórico e devolve `(pagina, por_pagina)`.
pub fn validar_pedido_historico(pedido: &PedidoHistorico) -> Result<(u32, u32), ErroContrato> {
    let por_pagina = pedido.por_pagina.unwrap_or(POR_PAGINA_PADRAO);
    if pedido.pagina == 0 || por_pagina == 0 || por_pagina > POR_PAGINA_MAXIMO {
        return Err(ErroContrato::novo(CodigoErro::PaginaInvalida));
    }
    Ok((pedido.pagina, por_pagina))
}

/// Confere a configuração do aviso semanal.
pub fn validar_config_aviso(config: &ConfigAvisoSemanal) -> Result<(), ErroContrato> {
    if config.hora > 23 || config.minuto > 59 {
        return Err(ErroContrato::novo(CodigoErro::ConfiguracaoInvalida));
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::Value;

    // Os mesmos arquivos são lidos pelo teste do TypeScript.
    const ANALISE: &str = include_str!("../../contrato/exemplos/analise.json");
    const PROGRESSO_ANALISE: &str = include_str!("../../contrato/exemplos/progresso_analise.json");
    const PROGRESSO_LIMPEZA: &str = include_str!("../../contrato/exemplos/progresso_limpeza.json");
    const OPERACAO_ATUAL: &str = include_str!("../../contrato/exemplos/operacao_atual.json");
    const PEDIDO_LIMPEZA: &str = include_str!("../../contrato/exemplos/pedido_limpeza.json");
    const PREVIA: &str = include_str!("../../contrato/exemplos/previa_limpeza.json");
    const RESULTADO_LIMPEZA: &str = include_str!("../../contrato/exemplos/resultado_limpeza.json");
    const PAGINA_HISTORICO: &str = include_str!("../../contrato/exemplos/pagina_historico.json");
    const AVISO_SEMANAL: &str = include_str!("../../contrato/exemplos/estado_aviso_semanal.json");
    const ERRO: &str = include_str!("../../contrato/exemplos/erro.json");

    fn ida_e_volta<T: DeserializeOwned + Serialize>(texto: &str) -> T {
        let original: Value = serde_json::from_str(texto).unwrap();
        let tipado: T = serde_json::from_str(texto).unwrap();
        let de_novo = serde_json::to_value(&tipado).unwrap();
        assert_eq!(original, de_novo, "o tipo Rust não reproduz o exemplo");
        tipado
    }

    fn agora() -> DateTime<Utc> {
        "2026-12-21T12:10:00Z".parse().unwrap()
    }

    fn analise() -> Analise {
        ida_e_volta(ANALISE)
    }

    fn cod(c: &str) -> CodigoItem {
        CodigoItem(c.to_string())
    }

    fn pedido(codigos: &[&str], bytes: u64) -> PedidoLimpeza {
        PedidoLimpeza {
            analise_id: analise().analise_id,
            previa_id: IdOperacao::default(),
            codigos: codigos.iter().map(|c| cod(c)).collect(),
            confirmacao: Confirmacao {
                confirmado: true,
                bytes_exibidos: bytes,
            },
        }
    }

    fn erro_de(r: Result<(), ErroContrato>) -> ErroContrato {
        r.unwrap_err()
    }

    #[test]
    fn exemplos_batem_com_os_tipos() {
        assert!(analise().invariantes_ok());
        ida_e_volta::<ProgressoAnalise>(PROGRESSO_ANALISE);
        let pl: ProgressoLimpeza = ida_e_volta(PROGRESSO_LIMPEZA);
        assert_eq!(pl.estado, EstadoOperacao::Cancelando);
        ida_e_volta::<OperacaoAtual>(OPERACAO_ATUAL);
        ida_e_volta::<PedidoLimpeza>(PEDIDO_LIMPEZA);
        ida_e_volta::<PreviaLimpeza>(PREVIA);
        assert!(ida_e_volta::<ResultadoLimpeza>(RESULTADO_LIMPEZA).invariantes_ok());
        ida_e_volta::<PaginaHistorico>(PAGINA_HISTORICO);
        ida_e_volta::<EstadoAvisoSemanal>(AVISO_SEMANAL);
        ida_e_volta::<ErroContrato>(ERRO);
    }

    #[test]
    fn pedido_de_exemplo_e_valido_e_a_previa_fecha_a_conta() {
        let a = analise();
        let p: PedidoLimpeza = serde_json::from_str(PEDIDO_LIMPEZA).unwrap();
        assert_eq!(validar_pedido_limpeza(&a, &p, agora()), Ok(()));

        let previa: PreviaLimpeza = serde_json::from_str(PREVIA).unwrap();
        assert!(previa.invariantes_ok());
        assert_eq!(previa.bytes_total, p.confirmacao.bytes_exibidos);
        assert_eq!(previa.bytes_total, total_selecionado(&a, &p.codigos));
        assert_eq!(
            previa.bytes_total,
            previa.bytes_para_lixeira + previa.bytes_definitivos
        );
        // A prévia foi pedida com todos os itens marcados; o pedido de limpeza
        // leva só os que não serão pulados.
        let pedidos: Vec<CodigoItem> = previa.itens.iter().map(|i| i.codigo.clone()).collect();
        let sem_pulo: Vec<CodigoItem> = previa
            .itens
            .iter()
            .filter(|i| i.sera_pulado.is_none())
            .map(|i| i.codigo.clone())
            .collect();
        assert_eq!(sem_pulo, p.codigos);
        assert!(previa.bytes_pulados > 0 && sem_pulo.len() < pedidos.len());
        let pedido_previa = PedidoPrevia {
            analise_id: a.analise_id.clone(),
            codigos: pedidos,
        };
        assert_eq!(validar_pedido_previa(&a, &pedido_previa, agora()), Ok(()));
        // O destino de cada linha da prévia é o da análise.
        for linha in &previa.itens {
            let u = a.unidade(&linha.codigo).unwrap();
            assert_eq!(Some(linha.destino), u.item.destino);
            assert_eq!(linha.tamanho_bytes, u.tamanho_bytes());
            assert_eq!(linha.tamanho_estimado, u.tamanho_estimado());
            assert_eq!(linha.item_pai.is_some(), u.sub.is_some());
        }
        let lixeira: u64 = previa
            .itens
            .iter()
            .filter(|i| i.destino == Destino::Lixeira && i.sera_pulado.is_none())
            .map(|i| i.tamanho_bytes)
            .sum();
        assert_eq!(lixeira, previa.bytes_para_lixeira);
    }

    #[test]
    fn exige_item_e_confirmacao() {
        assert_eq!(
            erro_de(validar_pedido_limpeza(&analise(), &pedido(&[], 0), agora())).codigo,
            CodigoErro::NenhumItemSelecionado
        );
        let mut p = pedido(&["temporarios_usuario"], 1000);
        p.confirmacao.confirmado = false;
        assert_eq!(
            erro_de(validar_pedido_limpeza(&analise(), &p, agora())).codigo,
            CodigoErro::ConfirmacaoAusente
        );
    }

    #[test]
    fn analise_vale_30_minutos() {
        let p = pedido(&["temporarios_usuario"], 1_500_000_000);
        let a = analise();
        let limite = a.criada_em + Duration::minutes(30);
        assert_eq!(
            validar_pedido_limpeza(&a, &p, limite - Duration::seconds(1)),
            Ok(())
        );
        assert_eq!(
            erro_de(validar_pedido_limpeza(&a, &p, limite)).codigo,
            CodigoErro::AnaliseExpirada
        );
    }

    #[test]
    fn recusa_analise_de_outro_id() {
        let mut p = pedido(&["temporarios_usuario"], 1000);
        p.analise_id = IdOperacao("outra".into());
        assert_eq!(
            erro_de(validar_pedido_limpeza(&analise(), &p, agora())).codigo,
            CodigoErro::AnaliseNaoEncontrada
        );
    }

    #[test]
    fn recusa_item_fora_da_lista() {
        let p = pedido(&["temporarios_usuario", "pasta_qualquer"], 1000);
        let e = erro_de(validar_pedido_limpeza(&analise(), &p, agora()));
        assert_eq!(e.codigo, CodigoErro::ItemDesconhecido);
        assert_eq!(e.item, Some(cod("pasta_qualquer")));
    }

    #[test]
    fn recusa_so_para_saber_bloqueado_e_item_com_sub_itens() {
        let a = analise();
        let e = erro_de(validar_pedido_limpeza(
            &a,
            &pedido(&["programa_grande_01"], 0),
            agora(),
        ));
        assert_eq!(e.codigo, CodigoErro::ItemNaoLimpavel);
        let e = erro_de(validar_pedido_limpeza(
            &a,
            &pedido(&["cache_chrome"], 1_100_000_000),
            agora(),
        ));
        assert_eq!(e.codigo, CodigoErro::ItemBloqueado);
        // O item que tem sub-itens não vale: só os sub-itens.
        let e = erro_de(validar_pedido_limpeza(
            &a,
            &pedido(&["downloads_antigos"], 3_200_000_000),
            agora(),
        ));
        assert_eq!(e.codigo, CodigoErro::ItemTemSubItens);
        assert_eq!(e.item, Some(cod("downloads_antigos")));
    }

    #[test]
    fn sub_item_bloqueado_nao_passa_mesmo_com_o_item_livre() {
        let mut a = analise();
        let item = a
            .itens
            .iter_mut()
            .find(|i| i.codigo.0 == "downloads_antigos")
            .unwrap();
        item.sub_itens[1].bloqueio = Some(Bloqueio {
            codigo: CodigoBloqueio::ProgramaEmUso,
        });
        let p = pedido(
            &["downloads_antigos_01", "downloads_antigos_02"],
            3_200_000_000,
        );
        let e = erro_de(validar_pedido_limpeza(&a, &p, agora()));
        assert_eq!(e.codigo, CodigoErro::ItemBloqueado);
        assert_eq!(e.item, Some(cod("downloads_antigos_02")));
        // O irmão livre continua valendo sozinho.
        let so_um = pedido(&["downloads_antigos_01"], 2_000_000_000);
        assert_eq!(validar_pedido_limpeza(&a, &so_um, agora()), Ok(()));
    }

    #[test]
    fn total_precisa_bater_e_repetido_conta_uma_vez() {
        let a = analise();
        let tamanho = a.item(&cod("temporarios_usuario")).unwrap().tamanho_bytes;
        let repetido = pedido(&["temporarios_usuario", "temporarios_usuario"], tamanho);
        assert_eq!(validar_pedido_limpeza(&a, &repetido, agora()), Ok(()));
        let errado = pedido(&["temporarios_usuario"], tamanho + 1);
        assert_eq!(
            erro_de(validar_pedido_limpeza(&a, &errado, agora())).codigo,
            CodigoErro::ConfirmacaoDivergente
        );
    }

    #[test]
    fn so_o_que_foi_pedido_entra_no_total() {
        // Sub-item sozinho: não arrasta os irmãos nem o item pai.
        let a = analise();
        assert_eq!(
            total_selecionado(&a, &[cod("downloads_antigos_02")]),
            1_200_000_000
        );
        assert_eq!(total_selecionado(&a, &[cod("nao_existe")]), 0);
    }

    #[test]
    fn acao_so_vale_na_lista_fixa_do_item() {
        let a = analise();
        let ok = PedidoAcaoItem {
            analise_id: a.analise_id.clone(),
            codigo: cod("programa_grande_01"),
            acao: AcaoItem::AbrirDesinstalar,
        };
        assert_eq!(validar_acao_item(&a, &ok), Ok(()));
        let em_item_comum = PedidoAcaoItem {
            codigo: cod("temporarios_usuario"),
            ..ok.clone()
        };
        assert_eq!(
            erro_de(validar_acao_item(&a, &em_item_comum)).codigo,
            CodigoErro::AcaoNaoPermitida
        );
        let desconhecido = PedidoAcaoItem {
            codigo: cod("downloads_antigos_01"),
            ..ok.clone()
        };
        assert_eq!(
            erro_de(validar_acao_item(&a, &desconhecido)).codigo,
            CodigoErro::ItemDesconhecido
        );
        let outra = PedidoAcaoItem {
            analise_id: IdOperacao("outra".into()),
            ..ok
        };
        assert_eq!(
            erro_de(validar_acao_item(&a, &outra)).codigo,
            CodigoErro::AnaliseNaoEncontrada
        );
    }

    #[test]
    fn invariantes_pegam_item_mal_formado() {
        let base = analise();
        // Bloqueado sem bloqueio.
        let mut copia = base.clone();
        copia.itens[0].estado = EstadoItem::Bloqueado;
        assert!(!copia.invariantes_ok());
        // Item fora do grupo seguro marcado.
        let mut copia = base.clone();
        copia.itens[1].vem_marcado = true;
        assert!(!copia.invariantes_ok());
        // Só para saber com destino.
        let mut copia = base.clone();
        copia.itens[4].destino = Some(Destino::Lixeira);
        assert!(!copia.invariantes_ok());
        // Soma dos sub-itens diferente do item.
        let mut copia = base.clone();
        copia.itens[1].tamanho_bytes += 1;
        assert!(!copia.invariantes_ok());
        // Código repetido entre sub-item e item.
        let mut copia = base.clone();
        copia.itens[1].sub_itens[0].codigo = cod("temporarios_usuario");
        assert!(!copia.invariantes_ok());
        // Data de uso confiável sem data.
        let mut copia = base;
        copia.itens[0].ultimo_uso_confiavel = true;
        assert!(!copia.invariantes_ok());
    }

    #[test]
    fn resultado_separa_liberado_de_lixeira() {
        let mut r: ResultadoLimpeza = serde_json::from_str(RESULTADO_LIMPEZA).unwrap();
        assert!(r.invariantes_ok());
        r.apagados[1].bytes_liberados = 10; // Lixeira não libera espaço
        assert!(!r.invariantes_ok());
        let mut r: ResultadoLimpeza = serde_json::from_str(RESULTADO_LIMPEZA).unwrap();
        r.bytes_liberados += 1; // total que não bate com a lista
        assert!(!r.invariantes_ok());
    }

    #[test]
    fn previa_deixa_o_pulado_fora_do_total() {
        let mut previa: PreviaLimpeza = serde_json::from_str(PREVIA).unwrap();
        assert!(previa.invariantes_ok());
        let pulado = previa
            .itens
            .iter()
            .find(|i| i.sera_pulado.is_some())
            .unwrap();
        assert_eq!(previa.bytes_pulados, pulado.tamanho_bytes);
        // Somar o pulado em `bytes_total` é recusado.
        previa.bytes_total += pulado.tamanho_bytes;
        previa.bytes_definitivos += pulado.tamanho_bytes;
        assert!(!previa.invariantes_ok());
    }

    #[test]
    fn bytes_nao_apagados_somam_pulados_e_erros() {
        let mut r: ResultadoLimpeza = serde_json::from_str(RESULTADO_LIMPEZA).unwrap();
        assert!(r.invariantes_ok());
        assert!(r.pulados.iter().all(|p| p.bytes_nao_apagados > 0));
        assert!(r.erros.iter().all(|e| e.bytes_nao_apagados > 0));
        // O que saiu, o que ficou e o anunciado fecham neste exemplo.
        assert_eq!(
            r.bytes_anunciados,
            r.bytes_liberados + r.bytes_enviados_lixeira + r.bytes_nao_apagados
        );
        r.bytes_nao_apagados += 1;
        assert!(!r.invariantes_ok());
    }

    #[test]
    fn item_limpo_em_parte_aparece_em_apagados_e_em_pulados() {
        let r: ResultadoLimpeza = serde_json::from_str(RESULTADO_LIMPEZA).unwrap();
        let parcial = cod("temporarios_usuario");
        let apagado = r.apagados.iter().find(|a| a.codigo == parcial).unwrap();
        let pulado = r.pulados.iter().find(|p| p.codigo == parcial).unwrap();
        // O que saiu mais o que ficou fecha com o que a análise mostrou.
        assert_eq!(
            apagado.arquivos_apagados + pulado.arquivos_pulados,
            analise().item(&parcial).unwrap().quantidade_arquivos
        );
        assert_eq!(pulado.motivo, MotivoPulo::EmUso);
        assert!(r.invariantes_ok());
    }

    #[test]
    fn historico_e_aviso_validam_limites() {
        let ok = PedidoHistorico {
            pagina: 1,
            por_pagina: None,
        };
        assert_eq!(validar_pedido_historico(&ok), Ok((1, POR_PAGINA_PADRAO)));
        for ruim in [
            PedidoHistorico {
                pagina: 0,
                por_pagina: None,
            },
            PedidoHistorico {
                pagina: 1,
                por_pagina: Some(0),
            },
            PedidoHistorico {
                pagina: 1,
                por_pagina: Some(101),
            },
        ] {
            assert_eq!(
                validar_pedido_historico(&ruim).unwrap_err().codigo,
                CodigoErro::PaginaInvalida
            );
        }
        let mut c = ConfigAvisoSemanal {
            ligado: true,
            dia: DiaSemana::Sexta,
            hora: 23,
            minuto: 59,
        };
        assert_eq!(validar_config_aviso(&c), Ok(()));
        c.hora = 24;
        assert_eq!(
            validar_config_aviso(&c).unwrap_err().codigo,
            CodigoErro::ConfiguracaoInvalida
        );
    }

    #[test]
    fn codigo_de_item_so_aceita_formato_da_lista() {
        for ok in ["cache_npm", "a1", "x_9"] {
            assert!(cod(ok).eh_valido(), "{ok}");
        }
        for ruim in ["", "Cache", "a-b", "a b", "../x", "c:\\x", &"a".repeat(65)] {
            assert!(!cod(ruim).eh_valido(), "{ruim}");
        }
    }

    /// Caminho de arquivo só pode aparecer em `caminho_exibicao`.
    fn sem_caminho_fora_de_exibicao(v: &Value) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    if k != "caminho_exibicao" {
                        sem_caminho_fora_de_exibicao(x);
                    }
                }
            }
            Value::Array(l) => l.iter().for_each(sem_caminho_fora_de_exibicao),
            Value::String(t) => {
                assert!(
                    !t.contains(":\\") && !t.contains('/'),
                    "caminho fora de caminho_exibicao: {t}"
                );
            }
            _ => {}
        }
    }

    #[test]
    fn exemplos_nao_tem_caminho_de_arquivo() {
        for texto in [
            ANALISE,
            PROGRESSO_ANALISE,
            PROGRESSO_LIMPEZA,
            OPERACAO_ATUAL,
            PEDIDO_LIMPEZA,
            PREVIA,
            RESULTADO_LIMPEZA,
            PAGINA_HISTORICO,
            AVISO_SEMANAL,
            ERRO,
        ] {
            let v: Value = serde_json::from_str(texto).unwrap();
            sem_caminho_fora_de_exibicao(&v);
            assert!(!texto.contains("Users"), "pasta de usuário no exemplo");
        }
    }

    #[test]
    fn so_o_sub_item_tem_caminho_e_o_pedido_nao_aceita_caminho() {
        let v: Value = serde_json::from_str(ANALISE).unwrap();
        let subs = v["itens"][1]["sub_itens"].as_array().unwrap();
        assert!(subs.iter().all(|s| s["caminho_exibicao"].is_string()));
        // Um campo `caminho` no pedido é ignorado e nunca volta na resposta.
        let com_caminho = r#"{"analise_id":"x","codigos":["a"],"caminho":"C:\\x",
            "confirmacao":{"confirmado":true,"bytes_exibidos":0}}"#;
        let p: PedidoLimpeza = serde_json::from_str(com_caminho).unwrap();
        assert!(!serde_json::to_string(&p).unwrap().contains("caminho"));
    }
}
