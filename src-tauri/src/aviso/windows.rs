//! Parte do aviso que fala com o Windows: o Agendador de Tarefas (`schtasks`)
//! e a notificação. Roda como o usuário atual, sem administrador.
//!
//! O que é registrado (e removido ao desligar o aviso ou pelo desinstalador):
//! - a tarefa `Varrebit - Aviso semanal <SID>` no Agendador, uma por conta;
//! - `HKCU\Software\Classes\AppUserModelId\<id>`: o nome "Varrebit" na
//!   notificação;
//! - `HKCU\Software\Classes\varrebit-aviso`: faz o clique na notificação
//!   abrir o app na análise.
//!
//! Nada de `Run` do Registro nem pasta Inicializar.

use super::{
    criar_com_desfazer, Agendador, Falhou, Notificador, PassosDoAgendamento, ARG_ABRIR_ANALISE,
    ARG_SO_ANALISAR, NOME_TAREFA,
};
use crate::analise::raizes::pasta_do_windows;
use crate::contrato::{ConfigAvisoSemanal, DiaSemana};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const SEM_JANELA: u32 = 0x0800_0000;
/// Identificador do app nas notificações (o mesmo `identifier` do Tauri).
pub const AUMID: &str = "com.sthevandev.varrebit";
const PROTOCOLO: &str = "varrebit-aviso";

fn do_sistema(subpasta: &[&str], nome: &str) -> Result<PathBuf, Falhou> {
    let mut p = pasta_do_windows().ok_or(Falhou)?;
    p.push("System32");
    for s in subpasta {
        p.push(s);
    }
    p.push(nome);
    Ok(p)
}

fn comando(programa: &Path) -> Command {
    let mut c = Command::new(programa);
    c.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(SEM_JANELA);
    c
}

fn escapar_xml(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn dia_xml(d: DiaSemana) -> &'static str {
    match d {
        DiaSemana::Segunda => "Monday",
        DiaSemana::Terca => "Tuesday",
        DiaSemana::Quarta => "Wednesday",
        DiaSemana::Quinta => "Thursday",
        DiaSemana::Sexta => "Friday",
        DiaSemana::Sabado => "Saturday",
        DiaSemana::Domingo => "Sunday",
    }
}

/// Definição da tarefa: uma vez por semana, no dia e hora escolhidos; se o
/// computador estava desligado, roda quando ligar; sem administrador; só com a
/// pessoa conectada; para se passar de 15 minutos.
pub fn xml_da_tarefa(config: &ConfigAvisoSemanal, exe: &Path, usuario: Option<&str>) -> String {
    let usuario = usuario
        .map(|u| format!("<UserId>{}</UserId>", escapar_xml(u)))
        .unwrap_or_default();
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Analisa o disco uma vez por semana e avisa o que dá para revisar. Nunca apaga nada sozinho.</Description>
  </RegistrationInfo>
  <Triggers>
    <CalendarTrigger>
      <StartBoundary>2026-01-05T{hora:02}:{minuto:02}:00</StartBoundary>
      <Enabled>true</Enabled>
      <ScheduleByWeek>
        <DaysOfWeek><{dia} /></DaysOfWeek>
        <WeeksInterval>1</WeeksInterval>
      </ScheduleByWeek>
    </CalendarTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      {usuario}
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT15M</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>{argumento}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        hora = config.hora,
        minuto = config.minuto,
        dia = dia_xml(config.dia),
        exe = escapar_xml(&exe.to_string_lossy()),
        argumento = ARG_SO_ANALISAR,
    )
}

/// A raiz do Agendador é uma só para o computador inteiro: com um nome fixo, a
/// primeira conta ocuparia o nome e as outras não ligariam o aviso. O SID
/// identifica a conta, não muda e não mostra o nome de usuário. Sem SID não há
/// nome: o desinstalador não removeria uma tarefa criada com outro.
fn nome_da_tarefa(sid: Option<String>) -> Option<String> {
    sid.map(|sid| format!("{NOME_TAREFA} {sid}"))
}

/// SID da conta que está rodando (ex.: `S-1-5-21-...-1001`).
fn sid_da_conta() -> Option<String> {
    // SAFETY: o token é aberto, lido e fechado aqui; `dados` tem o tamanho que o
    // Windows pediu e o alinhamento de `TOKEN_USER`; o texto devolvido é copiado
    // antes de ser liberado.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).ok()?;
        let mut tamanho = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut tamanho);
        let mut dados = vec![0u64; (tamanho as usize).div_ceil(8)];
        let lido = GetTokenInformation(
            token,
            TokenUser,
            Some(dados.as_mut_ptr().cast()),
            tamanho,
            &mut tamanho,
        );
        let _ = CloseHandle(token);
        lido.ok()?;
        let usuario = &*dados.as_ptr().cast::<TOKEN_USER>();
        let mut texto = PWSTR::null();
        ConvertSidToStringSidW(usuario.User.Sid, &mut texto).ok()?;
        let sid = texto.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(texto.0.cast())));
        sid
    }
}

/// Agendador de verdade: `schtasks.exe` + as duas chaves do usuário.
pub struct AgendadorWindows {
    exe: PathBuf,
    nome: Option<String>,
}

impl AgendadorWindows {
    pub fn novo(exe: PathBuf) -> Self {
        Self {
            exe,
            nome: nome_da_tarefa(sid_da_conta()),
        }
    }

    /// Só nos testes: outro nome de tarefa, para nunca colidir com a real.
    #[cfg(test)]
    pub fn com_nome(exe: PathBuf, nome: &str) -> Self {
        Self {
            exe,
            nome: Some(nome.to_string()),
        }
    }

    fn nome(&self) -> Result<&str, Falhou> {
        self.nome.as_deref().ok_or(Falhou)
    }

    fn schtasks(&self) -> Result<Command, Falhou> {
        Ok(comando(&do_sistema(&[], "schtasks.exe")?))
    }

    fn registrar_notificacao(&self) -> Result<(), Falhou> {
        let raiz = RegKey::predef(HKEY_CURRENT_USER);
        let (aumid, _) = raiz
            .create_subkey(format!(r"Software\Classes\AppUserModelId\{AUMID}"))
            .map_err(|_| Falhou)?;
        aumid
            .set_value("DisplayName", &"Varrebit")
            .map_err(|_| Falhou)?;
        let (proto, _) = raiz
            .create_subkey(format!(r"Software\Classes\{PROTOCOLO}"))
            .map_err(|_| Falhou)?;
        proto.set_value("", &"URL:Varrebit").map_err(|_| Falhou)?;
        proto.set_value("URL Protocol", &"").map_err(|_| Falhou)?;
        let (cmd, _) = raiz
            .create_subkey(format!(r"Software\Classes\{PROTOCOLO}\shell\open\command"))
            .map_err(|_| Falhou)?;
        cmd.set_value(
            "",
            &format!("\"{}\" {ARG_ABRIR_ANALISE}", self.exe.display()),
        )
        .map_err(|_| Falhou)
    }

    fn esquecer_notificacao(&self) -> Result<(), Falhou> {
        let raiz = RegKey::predef(HKEY_CURRENT_USER);
        for caminho in [
            format!(r"Software\Classes\AppUserModelId\{AUMID}"),
            format!(r"Software\Classes\{PROTOCOLO}"),
        ] {
            match raiz.delete_subkey_all(&caminho) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(Falhou),
            }
        }
        Ok(())
    }
}

impl AgendadorWindows {
    /// Escreve o XML da tarefa e pede ao Agendador para criá-la (ou atualizá-la).
    fn gravar_tarefa_xml(&self, config: &ConfigAvisoSemanal) -> Result<(), Falhou> {
        let usuario = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
            (Ok(d), Ok(u)) if !d.is_empty() && !u.is_empty() => Some(format!("{d}\\{u}")),
            _ => None,
        };
        let xml = xml_da_tarefa(config, &self.exe, usuario.as_deref());
        // O Agendador lê o XML em UTF-16 com BOM.
        let mut bytes: Vec<u8> = vec![0xFF, 0xFE];
        for u in std::ffi::OsString::from(xml).encode_wide() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let arquivo = std::env::temp_dir().join(format!(
            "varrebit-aviso-{}-{}.xml",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&arquivo, bytes).map_err(|_| Falhou)?;
        let saida = self
            .schtasks()?
            .args(["/Create", "/F", "/TN", self.nome()?, "/XML"])
            .arg(&arquivo)
            .status();
        let _ = std::fs::remove_file(&arquivo);
        match saida {
            Ok(s) if s.success() => Ok(()),
            _ => Err(Falhou),
        }
    }
}

struct Passos<'a> {
    ag: &'a AgendadorWindows,
    config: &'a ConfigAvisoSemanal,
}

impl PassosDoAgendamento for Passos<'_> {
    fn tarefa_existe(&self) -> bool {
        self.ag.existe()
    }
    fn gravar_tarefa(&self) -> Result<(), Falhou> {
        self.ag.gravar_tarefa_xml(self.config)
    }
    fn registrar_notificacao(&self) -> Result<(), Falhou> {
        self.ag.registrar_notificacao()
    }
    fn esquecer_notificacao(&self) -> Result<(), Falhou> {
        self.ag.esquecer_notificacao()
    }
}

impl Agendador for AgendadorWindows {
    fn criar(&self, config: &ConfigAvisoSemanal) -> Result<(), Falhou> {
        // Sem nome, nem chega a registrar a notificação.
        self.nome()?;
        criar_com_desfazer(&Passos { ag: self, config })
    }

    fn remover(&self) -> Result<(), Falhou> {
        let nome = self.nome()?;
        if self.existe() {
            let s = self
                .schtasks()?
                .args(["/Delete", "/F", "/TN", nome])
                .status()
                .map_err(|_| Falhou)?;
            if !s.success() && self.existe() {
                return Err(Falhou);
            }
        }
        self.esquecer_notificacao()
    }

    fn existe(&self) -> bool {
        let (Ok(nome), Ok(mut c)) = (self.nome(), self.schtasks()) else {
            return false;
        };
        c.args(["/Query", "/TN", nome])
            .status()
            .is_ok_and(|s| s.success())
    }
}

/// Notificação do Windows (toast) pelo PowerShell do sistema. O texto só tem
/// frases fixas e um tamanho já formatado; clicar abre o app na análise.
pub struct NotificadorWindows;

impl Notificador for NotificadorWindows {
    fn avisar(&self, bytes: u64) -> Result<(), Falhou> {
        let tamanho = super::formatar_tamanho(bytes);
        let titulo = format!("Há {tamanho} para revisar");
        let corpo = "Abra o Varrebit para ver o que dá para limpar. Nada é apagado sozinho.";
        let xml = format!(
            "<toast activationType=\"protocol\" launch=\"{PROTOCOLO}://analise\"><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
            escapar_xml(&titulo),
            escapar_xml(corpo)
        );
        let script = format!(
            "$ErrorActionPreference='Stop';\
             [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null;\
             [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null;\
             $x = New-Object Windows.Data.Xml.Dom.XmlDocument;\
             $x.LoadXml('{}');\
             $t = New-Object Windows.UI.Notifications.ToastNotification $x;\
             [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{AUMID}').Show($t)",
            xml.replace('\'', "''")
        );
        let s = comando(&do_sistema(
            &["WindowsPowerShell", "v1.0"],
            "powershell.exe",
        )?)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ])
        .status()
        .map_err(|_| Falhou)?;
        if s.success() {
            Ok(())
        } else {
            Err(Falhou)
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cada_conta_tem_o_seu_nome_de_tarefa() {
        let ag = AgendadorWindows::novo(PathBuf::from("varrebit.exe"));
        let nome = ag.nome().expect("a conta tem SID");
        assert!(nome.starts_with(&format!("{NOME_TAREFA} S-1-")), "{nome}");
    }

    #[test]
    fn sem_sid_nao_ha_nome_de_tarefa() {
        assert_eq!(nome_da_tarefa(None), None);
    }

    fn config() -> ConfigAvisoSemanal {
        ConfigAvisoSemanal {
            ligado: true,
            dia: DiaSemana::Sexta,
            hora: 18,
            minuto: 5,
        }
    }

    #[test]
    fn xml_tem_dia_hora_sem_admin_e_o_argumento_de_so_analisar() {
        let xml = xml_da_tarefa(
            &config(),
            Path::new(r"C:\Apps\Varrebit & Cia\varrebit.exe"),
            Some(r"PC\ana"),
        );
        assert!(xml.contains("<Friday />"));
        assert!(xml.contains("T18:05:00"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(xml.contains("<StartWhenAvailable>true</StartWhenAvailable>"));
        assert!(xml.contains("<Arguments>--aviso-semanal</Arguments>"));
        assert!(xml.contains(r"Varrebit &amp; Cia"));
        assert!(xml.contains(r"<UserId>PC\ana</UserId>"));
        assert!(!xml.contains("HighestAvailable"));
    }

    /// Só na CI: cria de verdade uma tarefa de teste (nome próprio), confere,
    /// atualiza e remove. Nunca roda no computador de quem desenvolve.
    #[test]
    #[ignore = "usa o Agendador de Tarefas de verdade e só roda na CI"]
    fn real_aviso_agendador_cria_atualiza_e_remove_a_tarefa() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("fora da CI: pulado (criaria uma tarefa agendada de verdade)");
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let ag = AgendadorWindows::com_nome(exe, "Varrebit - Aviso semanal (teste da CI)");
        // Limpa restos de uma execução anterior e parte do zero.
        let _ = ag.remover();
        assert!(!ag.existe(), "a tarefa de teste não devia existir");

        let mut c = config();
        let criou = ag.criar(&c);
        // Aconteça o que acontecer, remove no fim.
        let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            assert_eq!(criou, Ok(()), "schtasks recusou o XML da tarefa");
            assert!(ag.existe(), "a tarefa devia existir depois de criar");
            // Atualizar (outro dia e hora) não duplica nem falha.
            c.dia = DiaSemana::Domingo;
            c.hora = 7;
            assert_eq!(ag.criar(&c), Ok(()));
            assert!(ag.existe());
            // O XML guardado pelo Windows tem o novo dia e o modo "só analisar".
            let saida = ag
                .schtasks_com_saida(&["/Query", "/TN", ag.nome().unwrap(), "/XML"])
                .expect("consulta do XML");
            assert!(
                saida.contains("Sunday"),
                "o dia novo não foi gravado: {saida}"
            );
            assert!(saida.contains("--aviso-semanal"));
            // O Windows omite o nível padrão (LeastPrivilege) ao exportar; o que importa é
            // que a tarefa NÃO pede privilégio máximo.
            assert!(
                !saida.contains("HighestAvailable"),
                "a tarefa não pode pedir administrador: {saida}"
            );
        }));
        let removeu = ag.remover();
        assert_eq!(removeu, Ok(()));
        assert!(!ag.existe(), "a tarefa devia sumir depois de remover");
        // Remover de novo não é erro.
        assert_eq!(ag.remover(), Ok(()));
        // As chaves do usuário também foram embora.
        let raiz = RegKey::predef(HKEY_CURRENT_USER);
        assert!(raiz
            .open_subkey(format!(r"Software\Classes\{PROTOCOLO}"))
            .is_err());
        assert!(raiz
            .open_subkey(format!(r"Software\Classes\AppUserModelId\{AUMID}"))
            .is_err());
        if let Err(p) = resultado {
            std::panic::resume_unwind(p);
        }
    }

    /// Só na CI: tenta mostrar a notificação. O runner não tem área de
    /// trabalho de verdade, então o resultado só é registrado, sem falhar.
    #[test]
    #[ignore = "mostra uma notificação de verdade e só roda na CI"]
    fn real_aviso_notificacao_tenta_mostrar() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            eprintln!("fora da CI: pulado");
            return;
        }
        let ag = AgendadorWindows::com_nome(
            std::env::current_exe().unwrap(),
            "Varrebit - Aviso semanal (teste da CI)",
        );
        ag.registrar_notificacao().expect("registrar a notificação");
        let r = NotificadorWindows.avisar(5 * 1024 * 1024 * 1024);
        eprintln!("NOTIFICACAO real: {r:?} (Err no runner sem área de trabalho não é falha)");
        ag.esquecer_notificacao().expect("esquecer a notificação");
    }

    impl AgendadorWindows {
        pub(super) fn schtasks_com_saida(&self, args: &[&str]) -> Option<String> {
            let mut c = Command::new(do_sistema(&[], "schtasks.exe").ok()?);
            c.args(args).creation_flags(SEM_JANELA);
            let o = c.output().ok()?;
            o.status
                .success()
                .then(|| String::from_utf8_lossy(&o.stdout).replace('\0', ""))
        }
    }
}
