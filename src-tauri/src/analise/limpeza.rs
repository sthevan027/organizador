//! Motor de limpeza: apaga só o que a análise mostrou e a pessoa confirmou.
//!
//! Regras que valem para tudo aqui:
//! - O motor só conhece itens da lista fixa, por código. Nunca recebe caminho.
//! - Antes de cada item e de cada arquivo ele confere de novo (atalhos,
//!   programas abertos, mudanças). Na dúvida, pula.
//! - Nada é apagado fora das pastas do usuário e da Lixeira (veja [`Limites`]).
//! - Atalhos de pasta (junção, link simbólico) nunca são seguidos.
//! - Downloads e restos de programas vão para a Lixeira, nunca são apagados de vez.

#[cfg(windows)]
use super::aberto::{
    abrir, apagar_pelo_handle, instante, soltar_somente_leitura, Aberto, Erro, DELETE, LISTAR,
};
use super::itens::{
    abertos_agora, chave_de_pasta, envolve_o_path, projeto_parado, tem_arquivo,
    tem_arquivo_com_extensao, tem_executavel, Alvo, ProgramasAbertos, TipoAlvo, Verif,
};
use super::lixeira::{cabe_na_lixeira, Lixeira};
use super::raizes::Raizes;
use super::sistema::Sistema;
use super::varredura::{
    caminho_longo, eh_atalho, mais_velho_que, sem_prefixo, varrer, Contexto, Varrido,
};
use crate::contrato::{
    Analise, CodigoErro, CodigoItem, Destino, ErroItem, EstadoOperacao, IdOperacao, ItemApagado,
    ItemPrevia, ItemPulado, MotivoPulo, PreviaLimpeza, ResultadoLimpeza, Unidade,
};
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};
#[cfg(windows)]
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_READONLY, FILE_READ_ATTRIBUTES,
    FILE_WRITE_ATTRIBUTES,
};

/// Fundo máximo de pastas dentro de uma pasta; além disso, pula.
const FUNDO_MAXIMO: u32 = 400;
/// Quanto tempo a lista de programas abertos vale antes de ser pedida de novo.
const VALIDADE_PROGRAMAS: Duration = Duration::from_secs(3);

// ---------------------------------------------------------------------------
// Ajudante com administrador (Tarefa 8). Aqui só o contrato.
// ---------------------------------------------------------------------------

/// Por que a ação com administrador não deu certo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FalhaAdmin {
    /// A ação não começou: nada mudou.
    Negado,
    /// A ação começou e falhou ou demorou demais: não dá para confirmar.
    Incerto,
}

pub trait Admin: Send + Sync {
    /// O ajudante com administrador existe e pode ser chamado?
    fn disponivel(&self) -> bool;
    /// Limpa o item (por código) e devolve os bytes liberados.
    fn executar(&self, codigo: &str) -> Result<u64, FalhaAdmin>;
}

/// Ainda não existe: itens que pedem administrador são recusados.
pub struct AdminIndisponivel;

impl Admin for AdminIndisponivel {
    fn disponivel(&self) -> bool {
        false
    }
    fn executar(&self, _codigo: &str) -> Result<u64, FalhaAdmin> {
        Err(FalhaAdmin::Negado)
    }
}

// ---------------------------------------------------------------------------
// Onde é permitido apagar
// ---------------------------------------------------------------------------

/// As únicas pastas em que o motor apaga. Em teste, tudo isto fica dentro da
/// pasta de teste, e qualquer caminho fora dela é recusado.
pub struct Limites {
    /// Pastas do usuário em que se apaga (dentro delas, nunca elas mesmas).
    apagaveis: Vec<PathBuf>,
    /// A Lixeira do disco do sistema (ela mesma pode ser esvaziada).
    lixeira: PathBuf,
    /// Pontos de partida confiáveis para conferir atalhos no caminho.
    confiaveis: Vec<PathBuf>,
    pub disco: PathBuf,
}

/// Caminho como lista de partes comparáveis (minúsculas, sem `\\?\`).
/// `None` para caminho relativo ou com `..`.
pub(crate) fn partes(p: &Path) -> Option<Vec<String>> {
    let p = sem_prefixo(p);
    if !p.is_absolute() {
        return None;
    }
    let mut v = Vec::new();
    for c in p.components() {
        match c {
            Component::Prefix(x) => v.push(x.as_os_str().to_string_lossy().to_lowercase()),
            Component::RootDir => v.push("\\".to_string()),
            Component::Normal(s) => v.push(s.to_string_lossy().to_lowercase()),
            Component::CurDir => {}
            Component::ParentDir => return None,
        }
    }
    Some(v)
}

pub(crate) fn dentro(p: &[String], base: &[String], estrito: bool) -> bool {
    p.starts_with(base) && (!estrito || p.len() > base.len())
}

impl Limites {
    pub fn de(r: &Raizes) -> Self {
        // Base recusada não é lugar de apagar nem ponto de partida: quem passa
        // por ela é conferido pedaço a pedaço e para no atalho.
        let recusadas = r.bases_recusadas();
        let do_usuario: Vec<PathBuf> = [&r.usuario, &r.local_appdata, &r.appdata]
            .into_iter()
            .filter(|base| !recusadas.contains(base))
            .cloned()
            .collect();
        let mut confiaveis = do_usuario.clone();
        confiaveis.extend([r.windows.clone(), r.program_data.clone(), r.disco.clone()]);
        Self {
            apagaveis: do_usuario,
            lixeira: r.disco.join("$Recycle.Bin"),
            confiaveis,
            disco: r.disco.clone(),
        }
    }

    /// Limites do ajudante com administrador: só `Windows\Temp` (dentro dela,
    /// nunca ela mesma). Nada do usuário, nem a Lixeira.
    pub fn para_admin(windows: &Path, disco: &Path) -> Self {
        Self {
            apagaveis: vec![windows.join("Temp")],
            // Sem Lixeira aqui: o campo repete a única pasta permitida.
            lixeira: windows.join("Temp"),
            // Parte só da raiz do disco: a pasta Windows também é conferida.
            confiaveis: vec![disco.to_path_buf()],
            disco: disco.to_path_buf(),
        }
    }

    /// Um arquivo só pode ser apagado se estiver dentro de uma destas pastas.
    pub fn arquivo_permitido(&self, p: &Path) -> bool {
        let Some(pp) = partes(p) else { return false };
        self.apagaveis
            .iter()
            .chain(std::iter::once(&self.lixeira))
            .filter_map(|b| partes(b))
            .any(|b| dentro(&pp, &b, true))
    }

    /// A raiz de um item: dentro das pastas do usuário, ou a própria Lixeira.
    pub fn raiz_permitida(&self, p: &Path) -> bool {
        let Some(pp) = partes(p) else { return false };
        if partes(&self.lixeira).is_some_and(|l| dentro(&pp, &l, false)) {
            return true;
        }
        self.apagaveis
            .iter()
            .filter_map(|b| partes(b))
            .any(|b| dentro(&pp, &b, true))
    }

    /// O ponto de partida confiável mais perto do caminho.
    fn base_de(&self, p: &Path) -> Option<&PathBuf> {
        let pp = partes(p)?;
        self.confiaveis
            .iter()
            .filter(|b| partes(b).is_some_and(|bp| dentro(&pp, &bp, false)))
            .max_by_key(|b| partes(b).map_or(0, |bp| bp.len()))
    }
}

// ---------------------------------------------------------------------------
// Conferir um item antes de apagar (vale para a prévia e para a limpeza)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Veredito {
    Segue,
    Pula(MotivoPulo),
    /// O local já não existe.
    Sumiu,
}

pub struct Conferidor<'a> {
    pub sistema: &'a dyn Sistema,
    pub limites: &'a Limites,
    pub agora: SystemTime,
    pub corte: SystemTime,
    pub cancelar: &'a AtomicBool,
    abertos: Option<(Instant, Option<ProgramasAbertos>)>,
}

/// Anda do ponto confiável até o alvo olhando cada pedaço: atalho no meio do
/// caminho nunca é seguido.
pub(crate) fn andar(limites: &Limites, caminho: &Path) -> Veredito {
    let Some(base) = limites.base_de(caminho) else {
        return Veredito::Pula(MotivoPulo::AtalhoParaFora);
    };
    let n = sem_prefixo(base).components().count();
    let alvo = sem_prefixo(caminho);
    let mut it = alvo.components();
    let mut atual = PathBuf::new();
    for _ in 0..n {
        match it.next() {
            Some(c) => atual.push(c.as_os_str()),
            None => return Veredito::Pula(MotivoPulo::AtalhoParaFora),
        }
    }
    for c in it {
        atual.push(c.as_os_str());
        match fs::symlink_metadata(caminho_longo(&atual)) {
            Ok(m) if eh_atalho(&m) => return Veredito::Pula(MotivoPulo::AtalhoParaFora),
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Veredito::Sumiu,
            Err(_) => return Veredito::Pula(MotivoPulo::SemPermissao),
        }
    }
    Veredito::Segue
}

impl<'a> Conferidor<'a> {
    pub fn novo(
        sistema: &'a dyn Sistema,
        limites: &'a Limites,
        agora: SystemTime,
        corte: SystemTime,
        cancelar: &'a AtomicBool,
    ) -> Self {
        Self {
            sistema,
            limites,
            agora,
            corte,
            cancelar,
            abertos: None,
        }
    }

    fn abertos(&mut self) -> Option<&ProgramasAbertos> {
        let velho = self
            .abertos
            .as_ref()
            .is_none_or(|(t, _)| t.elapsed() > VALIDADE_PROGRAMAS);
        if velho {
            self.abertos = Some((Instant::now(), abertos_agora(self.sistema)));
        }
        self.abertos.as_ref().and_then(|(_, a)| a.as_ref())
    }

    pub fn conferir(&mut self, verif: &Verif, alvo: &Alvo) -> Veredito {
        if let Some(exe) = verif.navegador {
            // Não saber se o navegador está aberto vale como aberto.
            let aberto = self
                .sistema
                .processos()
                .is_none_or(|l| l.iter().any(|p| p == exe));
            if aberto {
                return Veredito::Pula(MotivoPulo::NavegadorAberto);
            }
        }
        if alvo.caminhos.is_empty() || !alvo.caminhos.iter().all(|c| self.limites.raiz_permitida(c))
        {
            return Veredito::Pula(MotivoPulo::AtalhoParaFora);
        }
        let mut algum = false;
        for c in &alvo.caminhos {
            match andar(self.limites, c) {
                Veredito::Segue => algum = true,
                Veredito::Sumiu => {}
                pula => return pula,
            }
        }
        if !algum {
            return Veredito::Sumiu;
        }
        match alvo.tipo {
            TipoAlvo::Locais | TipoAlvo::Download => Veredito::Segue,
            TipoAlvo::Lixeira => self.conferir_lixeira(alvo),
            TipoAlvo::Resto => self.conferir_resto(alvo),
            TipoAlvo::Compilacao | TipoAlvo::NodeModules => self.conferir_projeto(alvo),
        }
    }

    /// A Lixeira continua como a pessoa a viu? Se entrou algo, não se esvazia.
    fn conferir_lixeira(&mut self, alvo: &Alvo) -> Veredito {
        let mut ctx = Contexto::novo(self.cancelar, self.agora);
        match varrer(&alvo.caminhos[0], None, &mut ctx) {
            Ok(Varrido::Medido(m)) if m.bytes == alvo.bytes && m.arquivos == alvo.arquivos => {
                Veredito::Segue
            }
            Ok(Varrido::Atalho) => Veredito::Pula(MotivoPulo::AtalhoParaFora),
            Ok(Varrido::Inexistente) => Veredito::Sumiu,
            Ok(_) => Veredito::Pula(MotivoPulo::MudouDesdeAnalise),
            Err(_) => Veredito::Pula(MotivoPulo::Cancelado),
        }
    }

    fn conferir_resto(&mut self, alvo: &Alvo) -> Veredito {
        let pasta = &alvo.caminhos[0];
        let norma = alvo.norma.clone();
        // Sem a lista de programas abertos, nada de restos é tocado.
        match self.abertos() {
            None => return Veredito::Pula(MotivoPulo::EmUso),
            Some(a) if a.usa(pasta, &norma) => return Veredito::Pula(MotivoPulo::EmUso),
            Some(_) => {}
        }
        let Some(path) = self.sistema.pastas_do_path() else {
            return Veredito::Pula(MotivoPulo::EmUso);
        };
        let chaves: Vec<String> = path.iter().map(|p| chave_de_pasta(p)).collect();
        if envolve_o_path(pasta, &chaves) {
            return Veredito::Pula(MotivoPulo::MudouDesdeAnalise);
        }
        let mut ctx = Contexto::novo(self.cancelar, self.agora);
        match tem_executavel(pasta, &mut ctx) {
            Ok(false) => Veredito::Segue,
            Ok(true) => Veredito::Pula(MotivoPulo::MudouDesdeAnalise),
            Err(_) => Veredito::Pula(MotivoPulo::Cancelado),
        }
    }

    /// Pasta de compilação ou `node_modules`: arquivo do projeto ao lado, o
    /// Git ignora, nenhum arquivo dela está versionado e não há `.git` dentro.
    /// Sem resposta do Git, ou sem ler a pasta toda, não se apaga.
    fn conferir_projeto(&mut self, alvo: &Alvo) -> Veredito {
        let nao = Veredito::Pula(MotivoPulo::NaoEhDeProjeto);
        let (Some(projeto), Some(pasta)) = (alvo.projeto.as_ref(), alvo.caminhos.first()) else {
            return nao;
        };
        let Some(nome) = pasta.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return nao;
        };
        // A pasta fica direto dentro do projeto.
        if pasta.parent().and_then(partes) != partes(projeto) {
            return nao;
        }
        match andar(self.limites, projeto) {
            Veredito::Segue => {}
            outro => return outro,
        }
        let marcado = match nome.to_lowercase().as_str() {
            "target" => tem_arquivo(projeto, "Cargo.toml"),
            "node_modules" => tem_arquivo(projeto, "package.json"),
            "bin" | "obj" => tem_arquivo_com_extensao(projeto, &["csproj", "fsproj", "vbproj"]),
            _ => false,
        };
        if !marcado || !self.sistema.git_ignora(projeto, &nome) {
            return nao;
        }
        match self.sistema.git_versionados(projeto, &nome) {
            Some(false) => {}
            _ => return nao,
        }
        // `node_modules` só vai se o projeto continua parado há 60 dias: se
        // alguém mexeu nele depois da análise, fica. Na dúvida, fica.
        if alvo.tipo == TipoAlvo::NodeModules {
            let mut ctx = Contexto::novo(self.cancelar, self.agora);
            let (mut visitados, mut mais_novo) = (0, None);
            match projeto_parado(projeto, &mut ctx, 0, &mut visitados, &mut mais_novo) {
                Ok(true) => {}
                Ok(false) => return Veredito::Pula(MotivoPulo::Recente),
                Err(_) => return Veredito::Pula(MotivoPulo::Cancelado),
            }
        }
        // A pasta inteira é olhada antes de apagar o primeiro arquivo.
        let mut ctx = Contexto::novo(self.cancelar, self.agora);
        match varrer(pasta, None, &mut ctx) {
            Ok(Varrido::Medido(m)) if !m.tem_git && !m.estimado => Veredito::Segue,
            Ok(_) => nao,
            Err(_) => Veredito::Pula(MotivoPulo::Cancelado),
        }
    }
}

// ---------------------------------------------------------------------------
// Apagar
// ---------------------------------------------------------------------------

/// O que foi feito com uma unidade (item sem sub-itens ou sub-item).
#[derive(Default, Debug)]
pub struct Acum {
    pub apagados: u64,
    pub bytes: u64,
    /// (motivo, arquivos, bytes)
    pub pulos: Vec<(MotivoPulo, u64, u64)>,
    pub erro: Option<CodigoErro>,
    pub bytes_erro: u64,
    pub cancelado: bool,
    /// O item sumiu sem chegar à Lixeira: `apagados`/`bytes` valem, mas como
    /// apagado de vez (`sem_lixeira`).
    pub sem_lixeira: bool,
}

impl Acum {
    fn pular(&mut self, motivo: MotivoPulo, arquivos: u64, bytes: u64) {
        match self.pulos.iter_mut().find(|p| p.0 == motivo) {
            Some(p) => {
                p.1 += arquivos;
                p.2 += bytes;
            }
            None => self.pulos.push((motivo, arquivos, bytes)),
        }
    }

    fn bytes_pulados(&self) -> u64 {
        self.pulos.iter().map(|p| p.2).sum()
    }
}

pub struct Apagador<'a> {
    pub limites: &'a Limites,
    pub agora: SystemTime,
    pub corte: SystemTime,
    pub cancelar: &'a AtomicBool,
}

// Gancho só para os testes: chamado depois de listar uma pasta e antes de
// mexer nos itens dela.
#[cfg(test)]
type Gancho = Box<dyn Fn(&Path)>;
#[cfg(test)]
thread_local! {
    pub(crate) static GANCHO: std::cell::RefCell<Option<Gancho>> = std::cell::RefCell::new(None);
}

/// Nada é decidido só por caminho: cada pasta e arquivo é aberto sem seguir
/// atalho, conferido e apagado pelo próprio handle (veja [`super::aberto`]).
/// A pasta fica presa enquanto é listada, então ninguém a troca no meio.
#[cfg(windows)]
impl Apagador<'_> {
    /// Apaga o conteúdo de `dir`, sem entrar em atalhos. Só remove pasta que
    /// ficou vazia. `manter` deixa a própria pasta de pé.
    pub fn pasta(
        &self,
        dir: &Path,
        manter: bool,
        idade: Option<Duration>,
        ac: &mut Acum,
        fundo: u32,
    ) {
        let Some((aberta, pode_apagar)) = self.abrir_pasta(dir, manter, None, ac) else {
            return;
        };
        // Onde ela deveria estar: o caminho final do ponto confiável mais o
        // resto. Diferente disso, há um atalho no meio do caminho.
        if self.lugar_esperado(dir).as_ref() != Some(&aberta.final_) {
            ac.pular(MotivoPulo::AtalhoParaFora, 0, 0);
            return;
        }
        self.conteudo(dir, &aberta, pode_apagar && !manter, idade, ac, fundo);
    }

    fn lugar_esperado(&self, dir: &Path) -> Option<String> {
        let base = self.limites.base_de(dir)?;
        let resto = partes(dir)?.split_off(partes(base)?.len());
        // A base é de confiança: aqui o caminho dela é seguido como estiver.
        let base = fs::canonicalize(base).ok()?;
        let mut lugar = base.to_string_lossy().to_lowercase();
        lugar.truncate(lugar.trim_end_matches('\\').len());
        for parte in resto {
            lugar.push('\\');
            lugar.push_str(&parte);
        }
        Some(lugar)
    }

    /// Abre e prende a pasta. `bool`: dá para removê-la depois.
    fn abrir_pasta(
        &self,
        dir: &Path,
        manter: bool,
        raiz: Option<&str>,
        ac: &mut Acum,
    ) -> Option<(Aberto, bool)> {
        if self.cancelar.load(Ordering::Relaxed) {
            ac.cancelado = true;
            return None;
        }
        let ler = LISTAR | FILE_READ_ATTRIBUTES.0;
        let mut pode_apagar = !manter;
        let mut aberta = abrir(dir, if manter { ler } else { ler | DELETE }, true, raiz);
        // Sem direito (ou sem como) remover a pasta, o conteúdo ainda sai.
        if pode_apagar && matches!(aberta, Err(Erro::Negado | Erro::EmUso)) {
            pode_apagar = false;
            aberta = abrir(dir, ler, true, raiz);
        }
        match aberta {
            Ok(a) => return Some((a, pode_apagar)),
            Err(Erro::Sumiu) => {}
            // Atalho desde o começo: fica, sem aviso (nunca foi listado).
            Err(Erro::Recusado) if raiz.is_none() => {}
            Err(Erro::Recusado) => ac.pular(MotivoPulo::MudouDesdeAnalise, 0, 0),
            Err(Erro::EmUso) => ac.pular(MotivoPulo::EmUso, 0, 0),
            Err(_) => ac.pular(MotivoPulo::SemPermissao, 0, 0),
        }
        None
    }

    /// `aberta` é `dir`, presa até o fim.
    fn conteudo(
        &self,
        dir: &Path,
        aberta: &Aberto,
        remover: bool,
        idade: Option<Duration>,
        ac: &mut Acum,
        fundo: u32,
    ) {
        let lista = match fs::read_dir(caminho_longo(dir)) {
            Ok(l) => l,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    ac.pular(MotivoPulo::SemPermissao, 0, 0);
                }
                return;
            }
        };
        let entradas: Vec<_> = lista.flatten().collect();
        #[cfg(test)]
        GANCHO.with_borrow(|g| {
            if let Some(g) = g {
                g(dir);
            }
        });
        let antes = ac.apagados;
        let mut subpastas = Vec::new();
        for e in entradas {
            if self.cancelar.load(Ordering::Relaxed) {
                ac.cancelado = true;
                return;
            }
            let Ok(m) = e.metadata() else { continue };
            if eh_atalho(&m) {
                continue;
            }
            // O caminho de quem chamou, sem o que `read_dir` acrescenta.
            let p = dir.join(e.file_name());
            if m.is_dir() {
                subpastas.push(p);
            } else {
                self.arquivo(&p, &aberta.final_, &m, idade, ac);
            }
        }
        for s in subpastas {
            if fundo >= FUNDO_MAXIMO {
                ac.pular(MotivoPulo::SemPermissao, 0, 0);
                continue;
            }
            if let Some((sub, pode)) = self.abrir_pasta(&s, false, Some(&aberta.final_), ac) {
                self.conteudo(&s, &sub, pode, idade, ac, fundo + 1);
            }
            if ac.cancelado {
                return;
            }
        }
        if !remover {
            return;
        }
        // Pasta que ficou vazia depois da limpeza (o Windows recusa apagar
        // pasta com algo dentro). Com prazo, só sai a que também é antiga
        // (datas lidas ao abrir, antes de apagar o que tinha dentro).
        // `ac.apagados > antes` conta tudo o que saiu desde que esta pasta
        // começou, inclusive de subpastas: basta que algo dentro dela tenha
        // sido apagado, não que ela estivesse vazia por si.
        let pode = match idade {
            None => true,
            Some(i) => {
                ac.apagados > antes
                    && datas(&aberta.info).is_some_and(|(mo, cr)| {
                        mais_velho_que(mo.max(cr), self.agora, i) && mo <= self.corte
                    })
            }
        };
        if pode && self.limites.arquivo_permitido(dir) {
            let _ = apagar_pelo_handle(aberta.h);
        }
    }

    /// Surgiu ou mudou depois da análise (não estava no que a pessoa viu), ou é
    /// recente (nunca foi listado): não entra.
    fn entra(&self, datas: Option<(SystemTime, SystemTime)>, idade: Option<Duration>) -> bool {
        let Some((mo, cr)) = datas else { return false };
        let data = mo.max(cr);
        data <= self.corte && idade.is_none_or(|i| mais_velho_que(data, self.agora, i))
    }

    fn arquivo(
        &self,
        p: &Path,
        pasta: &str,
        listado: &fs::Metadata,
        idade: Option<Duration>,
        ac: &mut Acum,
    ) {
        if !self.entra(listado.modified().ok().zip(listado.created().ok()), idade) {
            return;
        }
        // A última barreira: nada fora das pastas permitidas é apagado.
        if !self.limites.arquivo_permitido(p) {
            ac.pular(MotivoPulo::AtalhoParaFora, 1, listado.len());
            return;
        }
        let acesso = DELETE | FILE_READ_ATTRIBUTES.0;
        let mut aberto = abrir(p, acesso | FILE_WRITE_ATTRIBUTES.0, false, Some(pasta));
        if matches!(aberto, Err(Erro::Negado)) {
            aberto = abrir(p, acesso, false, Some(pasta));
        }
        let apagado = aberto.and_then(|a| {
            // Vale o que o próprio arquivo aberto diz.
            if !self.entra(datas(&a.info), idade) {
                return Ok(None);
            }
            // "Somente leitura" não deixa apagar: a marca sai pelo mesmo handle.
            if a.info.dwFileAttributes & FILE_ATTRIBUTE_READONLY.0 != 0 {
                soltar_somente_leitura(a.h, a.info.dwFileAttributes)?;
            }
            apagar_pelo_handle(a.h)?;
            Ok(Some(
                (u64::from(a.info.nFileSizeHigh) << 32) | u64::from(a.info.nFileSizeLow),
            ))
        });
        let tamanho = listado.len();
        match apagado {
            Ok(Some(bytes)) => {
                ac.apagados += 1;
                ac.bytes += bytes;
            }
            Ok(None) | Err(Erro::Sumiu) => {}
            Err(Erro::EmUso) => ac.pular(MotivoPulo::EmUso, 1, tamanho),
            Err(Erro::Negado) => ac.pular(MotivoPulo::SemPermissao, 1, tamanho),
            Err(Erro::Recusado) => ac.pular(MotivoPulo::MudouDesdeAnalise, 1, tamanho),
            Err(Erro::Outro) => {
                ac.erro = Some(CodigoErro::Interno);
                ac.bytes_erro += tamanho;
            }
        }
    }
}

/// (escrita, criação) lidas do handle.
#[cfg(windows)]
fn datas(info: &BY_HANDLE_FILE_INFORMATION) -> Option<(SystemTime, SystemTime)> {
    instante(info.ftLastWriteTime).zip(instante(info.ftCreationTime))
}

/// Fora do Windows (só compila, não roda): nada é apagado.
#[cfg(not(windows))]
impl Apagador<'_> {
    pub fn pasta(&self, _: &Path, _: bool, _: Option<Duration>, _: &mut Acum, _: u32) {}
}

/// O que há dentro de uma pasta ou arquivo que vai para a Lixeira.
struct Medicao {
    bytes: u64,
    arquivos: u64,
    mais_novo: Option<SystemTime>,
    atalho: bool,
    ilegivel: bool,
}

fn medir(p: &Path, cancelar: &AtomicBool, fundo: u32, m: &mut Medicao) {
    if cancelar.load(Ordering::Relaxed) || fundo > FUNDO_MAXIMO {
        m.ilegivel = true;
        return;
    }
    let longo = caminho_longo(p);
    let Ok(meta) = fs::symlink_metadata(&longo) else {
        m.ilegivel = true;
        return;
    };
    if eh_atalho(&meta) {
        m.atalho = true;
        return;
    }
    if !meta.is_dir() {
        m.bytes += meta.len();
        m.arquivos += 1;
        if let (Ok(mo), Ok(cr)) = (meta.modified(), meta.created()) {
            m.mais_novo = m.mais_novo.max(Some(mo.max(cr)));
        } else {
            m.ilegivel = true;
        }
        return;
    }
    let Ok(lista) = fs::read_dir(&longo) else {
        m.ilegivel = true;
        return;
    };
    for e in lista {
        let Ok(e) = e else {
            m.ilegivel = true;
            continue;
        };
        medir(&e.path(), cancelar, fundo + 1, m);
        if m.atalho {
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// A limpeza inteira
// ---------------------------------------------------------------------------

pub struct Entrada<'a> {
    pub analise: &'a Analise,
    pub verifs: &'a HashMap<String, Verif>,
    pub corte: SystemTime,
    pub agora: SystemTime,
    pub codigos: Vec<CodigoItem>,
}

pub struct Dependencias<'a> {
    pub sistema: &'a dyn Sistema,
    pub raizes: &'a Raizes,
    pub lixeira: &'a dyn Lixeira,
    pub admin: &'a dyn Admin,
}

fn alvo_de<'a>(verifs: &'a HashMap<String, Verif>, u: &Unidade) -> Option<(&'a Verif, &'a Alvo)> {
    let verif = verifs.get(&u.item.codigo.0)?;
    let codigo = u.sub.map_or(&u.item.codigo, |s| &s.codigo);
    let alvo = verif.alvos.iter().find(|a| a.codigo == codigo.0)?;
    Some((verif, alvo))
}

fn nome_de(u: &Unidade) -> String {
    u.sub
        .map_or_else(|| u.item.nome.clone(), |s| s.nome.clone())
}

fn destino_de(u: &Unidade) -> Destino {
    u.item.destino.unwrap_or(Destino::Definitivo)
}

/// Deixa a Lixeira por primeiro e mantém a ordem pedida no resto. É assim que
/// a Lixeira é esvaziada antes de qualquer envio, em qualquer ordem de pedido.
pub fn ordenar(
    analise: &Analise,
    verifs: &HashMap<String, Verif>,
    codigos: &[CodigoItem],
) -> Vec<CodigoItem> {
    let mut vistos: Vec<CodigoItem> = Vec::new();
    for c in codigos {
        if !vistos.contains(c) {
            vistos.push(c.clone());
        }
    }
    let eh_lixeira = |c: &CodigoItem| {
        analise
            .unidade(c)
            .and_then(|u| alvo_de(verifs, &u).map(|(_, a)| a.tipo == TipoAlvo::Lixeira))
            .unwrap_or(false)
    };
    let (mut primeiro, resto): (Vec<_>, Vec<_>) = vistos.into_iter().partition(eh_lixeira);
    primeiro.extend(resto);
    primeiro
}

/// A prévia: confere de novo, agora, o que será pulado. Não apaga nada.
pub fn previa(entrada: &Entrada, dep: &Dependencias) -> PreviaLimpeza {
    let limites = Limites::de(dep.raizes);
    let parado = AtomicBool::new(false);
    let mut conf = Conferidor::novo(dep.sistema, &limites, entrada.agora, entrada.corte, &parado);
    let mut itens = Vec::new();
    let mut com_admin = Vec::new();
    let (mut lixeira, mut definitivos, mut pulados) = (0u64, 0u64, 0u64);
    for codigo in ordenar(entrada.analise, entrada.verifs, &entrada.codigos) {
        let Some(u) = entrada.analise.unidade(&codigo) else {
            continue;
        };
        let admin = u.item.precisa_admin;
        let sera_pulado = if admin {
            if dep.admin.disponivel() {
                com_admin.push(codigo.clone());
                None
            } else {
                Some(MotivoPulo::AdminNegado)
            }
        } else {
            match alvo_de(entrada.verifs, &u) {
                None => Some(MotivoPulo::MudouDesdeAnalise),
                Some((verif, alvo)) => match conf.conferir(verif, alvo) {
                    Veredito::Segue => None,
                    Veredito::Pula(m) => Some(m),
                    Veredito::Sumiu => Some(MotivoPulo::JaNaoExiste),
                },
            }
        };
        let destino = destino_de(&u);
        let tamanho = u.tamanho_bytes();
        match (sera_pulado, destino) {
            (Some(_), _) => pulados += tamanho,
            (None, Destino::Lixeira) => lixeira += tamanho,
            (None, Destino::Definitivo) => definitivos += tamanho,
        }
        itens.push(ItemPrevia {
            codigo: codigo.clone(),
            item_pai: u.sub.map(|_| u.item.codigo.clone()),
            nome: nome_de(&u),
            destino,
            tamanho_bytes: tamanho,
            tamanho_estimado: u.tamanho_estimado(),
            precisa_admin: admin,
            sera_pulado,
        });
    }
    PreviaLimpeza {
        analise_id: entrada.analise.analise_id.clone(),
        previa_id: IdOperacao::default(), // o motor preenche
        bytes_total: lixeira + definitivos,
        bytes_para_lixeira: lixeira,
        bytes_definitivos: definitivos,
        bytes_pulados: pulados,
        itens,
        com_admin,
    }
}

/// Quem é avisado a cada passo: item atual, itens concluídos, total e o
/// resultado até agora.
pub type Aviso<'a> = dyn FnMut(Option<&CodigoItem>, u32, u32, &ResultadoLimpeza) + 'a;

struct Pedaco<'a> {
    codigo: CodigoItem,
    item_pai: Option<CodigoItem>,
    nome: String,
    destino: Destino,
    alvo_bytes: u64,
    alvo_arquivos: u64,
    ac: &'a Acum,
}

fn lancar(res: &mut ResultadoLimpeza, p: Pedaco, sem_apagado: bool) {
    if !sem_apagado {
        let destino = if p.ac.sem_lixeira {
            Destino::Definitivo
        } else {
            p.destino
        };
        let (liberados, enviados) = match destino {
            Destino::Lixeira => (0, p.ac.bytes),
            Destino::Definitivo => (p.ac.bytes, 0),
        };
        res.apagados.push(ItemApagado {
            codigo: p.codigo.clone(),
            item_pai: p.item_pai.clone(),
            nome: p.nome.clone(),
            destino,
            sem_lixeira: p.ac.sem_lixeira,
            arquivos_apagados: p.ac.apagados,
            bytes_liberados: liberados,
            bytes_enviados_lixeira: enviados,
        });
        res.bytes_liberados += liberados;
        res.bytes_enviados_lixeira += enviados;
    }
    for (motivo, arquivos, bytes) in &p.ac.pulos {
        res.pulados.push(ItemPulado {
            codigo: p.codigo.clone(),
            item_pai: p.item_pai.clone(),
            nome: p.nome.clone(),
            motivo: *motivo,
            arquivos_pulados: *arquivos,
            bytes_nao_apagados: *bytes,
        });
        res.bytes_nao_apagados += bytes;
    }
    if p.ac.cancelado {
        let ficou = p
            .alvo_bytes
            .saturating_sub(p.ac.bytes + p.ac.bytes_pulados() + p.ac.bytes_erro);
        let arquivos = p
            .alvo_arquivos
            .saturating_sub(p.ac.apagados + p.ac.pulos.iter().map(|x| x.1).sum::<u64>());
        res.pulados.push(ItemPulado {
            codigo: p.codigo.clone(),
            item_pai: p.item_pai.clone(),
            nome: p.nome.clone(),
            motivo: MotivoPulo::Cancelado,
            arquivos_pulados: arquivos,
            bytes_nao_apagados: ficou,
        });
        res.bytes_nao_apagados += ficou;
    }
    if let Some(erro) = p.ac.erro {
        res.erros.push(ErroItem {
            codigo: p.codigo,
            item_pai: p.item_pai,
            nome: p.nome,
            erro,
            bytes_nao_apagados: p.ac.bytes_erro,
        });
        res.bytes_nao_apagados += p.ac.bytes_erro;
    }
}

/// Faz a limpeza item a item, preenchendo `res` aos poucos. Para assim que
/// `cancelar` vira verdadeiro; o que falta vai para `pulados` como `cancelado`.
pub fn rodar(
    entrada: &Entrada,
    dep: &Dependencias,
    cancelar: &AtomicBool,
    res: &mut ResultadoLimpeza,
    avisar: &mut Aviso,
) {
    let limites = Limites::de(dep.raizes);
    let mut conf = Conferidor::novo(
        dep.sistema,
        &limites,
        entrada.agora,
        entrada.corte,
        cancelar,
    );
    let apagador = Apagador {
        limites: &limites,
        agora: entrada.agora,
        corte: entrada.corte,
        cancelar,
    };
    let ordem = ordenar(entrada.analise, entrada.verifs, &entrada.codigos);
    let total = u32::try_from(ordem.len()).unwrap_or(u32::MAX);
    let mut cancelada = false;

    for (i, codigo) in ordem.iter().enumerate() {
        let feitos = u32::try_from(i).unwrap_or(u32::MAX);
        let Some(u) = entrada.analise.unidade(codigo) else {
            continue;
        };
        let item_pai = u.sub.map(|_| u.item.codigo.clone());
        let nome = nome_de(&u);
        let destino = destino_de(&u);
        let alvo_info = alvo_de(entrada.verifs, &u);
        let (bytes_u, arquivos_u) =
            alvo_info.map_or((u.tamanho_bytes(), 0), |(_, a)| (a.bytes, a.arquivos));

        if cancelar.load(Ordering::Relaxed) {
            cancelada = true;
        }
        if cancelada {
            let mut ac = Acum::default();
            ac.pular(MotivoPulo::Cancelado, arquivos_u, bytes_u);
            lancar(
                res,
                Pedaco {
                    codigo: codigo.clone(),
                    item_pai,
                    nome,
                    destino,
                    alvo_bytes: bytes_u,
                    alvo_arquivos: arquivos_u,
                    ac: &ac,
                },
                true,
            );
            continue;
        }
        avisar(Some(codigo), feitos, total, res);

        let mut ac = Acum::default();
        let mut sem_apagado = false;

        if u.item.precisa_admin {
            match dep.admin.executar(&codigo.0) {
                Ok(bytes) => {
                    ac.bytes = bytes;
                    ac.apagados = 1;
                }
                Err(falha) => {
                    let motivo = match falha {
                        FalhaAdmin::Negado => MotivoPulo::AdminNegado,
                        FalhaAdmin::Incerto => MotivoPulo::ResultadoIncerto,
                    };
                    ac.pular(motivo, arquivos_u, bytes_u);
                    sem_apagado = true;
                }
            }
        } else if let Some((verif, alvo)) = alvo_info {
            match conf.conferir(verif, alvo) {
                Veredito::Pula(m) => {
                    // Cancelado durante a conferência: vale para a operação,
                    // mesmo que este seja o último item.
                    cancelada |= m == MotivoPulo::Cancelado;
                    ac.pular(m, arquivos_u, bytes_u);
                    sem_apagado = true;
                }
                Veredito::Sumiu => {
                    // Já não existe: não é erro e não entra em nenhuma soma.
                    ac.pular(MotivoPulo::JaNaoExiste, 0, 0);
                    sem_apagado = true;
                }
                Veredito::Segue => match alvo.tipo {
                    TipoAlvo::Locais | TipoAlvo::Compilacao | TipoAlvo::NodeModules => {
                        let manter = alvo.tipo == TipoAlvo::Locais;
                        for raiz in &alvo.caminhos {
                            apagador.pasta(raiz, manter, alvo.idade, &mut ac, 0);
                            if ac.cancelado {
                                break;
                            }
                        }
                    }
                    TipoAlvo::Lixeira => esvaziar(alvo, dep, &limites, cancelar, &mut ac),
                    TipoAlvo::Download | TipoAlvo::Resto => {
                        enviar(alvo, dep, &apagador, &mut ac);
                        sem_apagado = ac.apagados == 0;
                    }
                },
            }
        } else {
            ac.pular(MotivoPulo::MudouDesdeAnalise, arquivos_u, bytes_u);
            sem_apagado = true;
        }

        if ac.cancelado {
            cancelada = true;
            sem_apagado = ac.apagados == 0;
        }
        // Item limpo em parte: o que saiu e o que ficou aparecem juntos.
        if ac.apagados == 0 && (!ac.pulos.is_empty() || ac.erro.is_some()) {
            sem_apagado = true;
        }
        lancar(
            res,
            Pedaco {
                codigo: codigo.clone(),
                item_pai,
                nome,
                destino,
                alvo_bytes: bytes_u,
                alvo_arquivos: arquivos_u,
                ac: &ac,
            },
            sem_apagado,
        );
    }
    res.estado = if cancelada || cancelar.load(Ordering::Relaxed) && ordem.len() > feitos_total(res)
    {
        EstadoOperacao::Cancelada
    } else {
        EstadoOperacao::Concluida
    };
    avisar(None, total, total, res);
}

/// Quantas unidades já têm alguma linha no resultado.
fn feitos_total(res: &ResultadoLimpeza) -> usize {
    let mut codigos: Vec<&CodigoItem> = res
        .apagados
        .iter()
        .map(|a| &a.codigo)
        .chain(res.pulados.iter().map(|p| &p.codigo))
        .chain(res.erros.iter().map(|e| &e.codigo))
        .collect();
    codigos.sort_by(|a, b| a.0.cmp(&b.0));
    codigos.dedup();
    codigos.len()
}

/// Esvazia a Lixeira (a conferência de "mudou" já foi feita).
fn esvaziar(
    alvo: &Alvo,
    dep: &Dependencias,
    limites: &Limites,
    cancelar: &AtomicBool,
    ac: &mut Acum,
) {
    if cancelar.load(Ordering::Relaxed) {
        ac.cancelado = true;
        return;
    }
    let medir_agora = || -> (u64, u64) {
        let parado = AtomicBool::new(false);
        let mut ctx = Contexto::novo(&parado, SystemTime::now());
        match varrer(&alvo.caminhos[0], None, &mut ctx) {
            Ok(Varrido::Medido(m)) => (m.bytes, m.arquivos),
            _ => (0, 0),
        }
    };
    let resposta = dep.lixeira.esvaziar(&limites.disco);
    let (bytes_depois, arquivos_depois) = medir_agora();
    let esvaziou = resposta.is_ok() || (bytes_depois == 0 && arquivos_depois == 0);
    if esvaziou {
        ac.bytes = alvo.bytes.saturating_sub(bytes_depois);
        ac.apagados = alvo.arquivos.saturating_sub(arquivos_depois);
    } else {
        // Falhou: não tenta de novo nesta limpeza.
        ac.erro = Some(CodigoErro::Interno);
        ac.bytes_erro = alvo.bytes;
    }
}

/// Manda uma pasta ou arquivo inteiro para a Lixeira (recuperável).
fn enviar(alvo: &Alvo, dep: &Dependencias, apagador: &Apagador, ac: &mut Acum) {
    let caminho = &alvo.caminhos[0];
    let mut m = Medicao {
        bytes: 0,
        arquivos: 0,
        mais_novo: None,
        atalho: false,
        ilegivel: false,
    };
    medir(caminho, apagador.cancelar, 0, &mut m);
    if apagador.cancelar.load(Ordering::Relaxed) {
        ac.cancelado = true;
        return;
    }
    let existe = fs::symlink_metadata(caminho_longo(caminho)).is_ok();
    let motivo = if !existe {
        // Já não existe: sem erro e sem soma.
        ac.pular(MotivoPulo::JaNaoExiste, 0, 0);
        return;
    } else if m.atalho {
        MotivoPulo::AtalhoParaFora
    } else if m.ilegivel {
        MotivoPulo::SemPermissao
    } else if m.mais_novo.is_some_and(|t| t > apagador.corte)
        || m.bytes != alvo.bytes
        || m.arquivos != alvo.arquivos
    {
        MotivoPulo::MudouDesdeAnalise
    } else if alvo
        .idade
        .zip(m.mais_novo)
        .is_some_and(|(i, t)| !mais_velho_que(t, apagador.agora, i))
    {
        MotivoPulo::Recente
    } else if !apagador.limites.raiz_permitida(caminho) {
        MotivoPulo::AtalhoParaFora
    } else if cabe_na_lixeira(dep.lixeira, caminho, m.bytes).is_err() {
        // Grande demais, ou sem como saber: o Windows apagaria de vez.
        // Na dúvida, não envia.
        MotivoPulo::NaoCabeNaLixeira
    } else {
        // `Ok` só vem quando o Windows confirmou que o item foi parar na
        // Lixeira; sumir do lugar não basta para contar como enviado. O
        // sumiço continua conferido como segunda trava.
        let aceitou = dep.lixeira.enviar(caminho).is_ok();
        let sumiu = matches!(
            fs::symlink_metadata(caminho_longo(caminho)),
            Err(ref e) if e.kind() == io::ErrorKind::NotFound
        );
        if aceitou && sumiu {
            ac.apagados = m.arquivos;
            ac.bytes = m.bytes;
            return;
        }
        if sumiu {
            // A Lixeira não confirmou, mas o item sumiu: foi apagado sem
            // passar por ela. Nunca dizer que "ficou onde estava".
            ac.apagados = m.arquivos;
            ac.bytes = m.bytes;
            ac.sem_lixeira = true;
            return;
        }
        // Sem confirmação e o item ainda existe: confere se perdeu uma parte
        // (pasta removida em parte). O que sumiu é `sem_lixeira`; o resto
        // ficou, e é a Lixeira que o recusou.
        let mut depois = Medicao {
            bytes: 0,
            arquivos: 0,
            mais_novo: None,
            atalho: false,
            ilegivel: false,
        };
        medir(caminho, apagador.cancelar, 0, &mut depois);
        if !depois.ilegivel && depois.bytes < m.bytes && depois.arquivos < m.arquivos {
            ac.apagados = m.arquivos - depois.arquivos;
            ac.bytes = m.bytes - depois.bytes;
            ac.sem_lixeira = true;
            ac.pular(MotivoPulo::LixeiraRecusou, depois.arquivos, depois.bytes);
            return;
        }
        // A Lixeira recusou: nunca se apaga de vez no lugar.
        MotivoPulo::LixeiraRecusou
    };
    ac.pular(motivo, alvo.arquivos, alvo.bytes);
}

/// Resultado vazio de uma limpeza que começa agora.
pub fn resultado_inicial(
    limpeza_id: IdOperacao,
    analise_id: IdOperacao,
    iniciada_em: chrono::DateTime<chrono::Utc>,
    bytes_anunciados: u64,
) -> ResultadoLimpeza {
    ResultadoLimpeza {
        limpeza_id,
        analise_id,
        estado: EstadoOperacao::EmAndamento,
        iniciada_em,
        terminada_em: iniciada_em,
        bytes_anunciados,
        bytes_liberados: 0,
        bytes_enviados_lixeira: 0,
        bytes_nao_apagados: 0,
        apagados: Vec::new(),
        pulados: Vec::new(),
        erros: Vec::new(),
    }
}
