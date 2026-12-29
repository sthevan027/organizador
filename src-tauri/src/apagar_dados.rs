//! "Apagar os dados do aplicativo" na desinstalação. O desinstalador chama o app
//! como usuário comum (`--remover-aviso --apagar-dados`): quem tem administrador
//! não apaga nada em pasta do usuário. Se mesmo assim o app abrir com
//! administrador, ele sai sem gravar nem apagar nada.
//!
//! Lista fixa de três pastas. Uma pasta que seja atalho ou junção fica como está,
//! e nada dentro delas é seguido para fora.

use crate::analise::raizes::Raizes;
use crate::analise::varredura::eh_atalho;
use crate::aviso::pasta_do_aviso;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::thread;
use std::time::Duration;

/// O mesmo `identifier` do `tauri.conf.json`: nome das pastas do navegador embutido.
pub(crate) const IDENTIFICADOR: &str = "com.sthevandev.varrebit";

/// Arquivos que o app cria na pasta "Varrebit", além dos provisórios.
const CONHECIDOS: [&str; 4] = [
    "aviso.json",
    "historico.json",
    "historico.corrompido.json",
    crate::atualizacao::ARQUIVO_DA_CONSULTA,
];

/// O navegador embutido pode levar uns segundos para soltar os arquivos.
const TENTATIVAS: u32 = 100_000;

/// Código de saída quando o app abre com administrador na desinstalação.
pub const COM_ADMINISTRADOR: i32 = 3;

/// Sinal que o desinstalador (`hooks.nsh`) procura: os dados ficaram. O
/// `RunAsUser` não devolve o código de saída, e um mutex não grava nada em disco.
const SINAL: &str = "Local\\varrebit-dados-ficaram";

/// Na dúvida (o Windows não informou), vale como administrador.
#[cfg(windows)]
pub fn com_administrador() -> bool {
    crate::ajudante::windows::elevacao() != Some(false)
}

#[cfg(not(windows))]
pub fn com_administrador() -> bool {
    false
}

/// Os modos chamados pelo desinstalador. `rodar` faz o trabalho e devolve os
/// códigos do aviso e dos dados; com administrador ele nem é chamado.
pub fn na_desinstalacao(
    elevado: bool,
    com_dados: bool,
    rodar: impl FnOnce() -> (i32, i32),
    avisar: impl FnOnce(),
) -> i32 {
    let (codigo, ficaram) = if elevado {
        (COM_ADMINISTRADOR, true)
    } else {
        let (aviso, dados) = rodar();
        (aviso.max(dados), dados != 0)
    };
    if com_dados && ficaram {
        avisar();
    }
    codigo
}

/// Mantém o sinal de pé tempo bastante para o desinstalador ver (ele olha a
/// cada meio segundo).
#[cfg(windows)]
pub fn avisar_que_ficaram() {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::CreateMutexW;
    // SAFETY: o mutex é criado e fechado aqui mesmo.
    unsafe {
        if let Ok(mutex) = CreateMutexW(None, false, &HSTRING::from(SINAL)) {
            thread::sleep(Duration::from_secs(3));
            let _ = CloseHandle(mutex);
        }
    }
}

#[cfg(not(windows))]
pub fn avisar_que_ficaram() {}

/// Apaga os dados do usuário atual. Devolve o código de saída do processo.
pub fn apagar_dados(raizes: &Raizes) -> i32 {
    let conhecidos = pasta_do_aviso(raizes);
    let pastas = [
        raizes.appdata.join(IDENTIFICADOR),
        raizes.local_appdata.join(IDENTIFICADOR),
    ];
    for _ in 0..TENTATIVAS {
        // Todas são tentadas mesmo se uma falhar.
        let proprios = apagar_conhecidos(&conhecidos);
        if pastas.each_ref().map(|p| apagar_pasta(p)) == [true; 2] && proprios {
            return 0;
        }
        thread::sleep(Duration::from_millis(500));
    }
    1
}

/// Na pasta "Varrebit" saem só os arquivos do app; a pasta, só se esvaziar.
/// `false` quando um arquivo do app pode ter ficado.
fn apagar_conhecidos(pasta: &Path) -> bool {
    match fs::symlink_metadata(pasta) {
        Err(e) => return e.kind() == ErrorKind::NotFound,
        // Atalho ou junção fica de propósito.
        Ok(m) if !m.is_dir() || eh_atalho(&m) => return true,
        Ok(_) => {}
    }
    let Ok(itens) = fs::read_dir(pasta) else {
        return false;
    };
    let mut tudo = true;
    for item in itens {
        let Ok(item) = item else {
            tudo = false;
            continue;
        };
        if item.file_name().to_str().is_some_and(eh_do_app) {
            tudo &= match fs::remove_file(item.path()) {
                Ok(()) => true,
                Err(e) => e.kind() == ErrorKind::NotFound,
            };
        }
    }
    let _ = fs::remove_dir(pasta);
    tudo
}

fn eh_do_app(nome: &str) -> bool {
    CONHECIDOS.contains(&nome)
        || (nome.ends_with(".tmp")
            && (nome.starts_with("aviso.json.") || nome.starts_with("historico.json.")))
}

/// `true` quando não há mais o que fazer com a pasta. `remove_dir_all` da
/// biblioteca padrão apaga um atalho interno sem entrar nele.
fn apagar_pasta(pasta: &Path) -> bool {
    match fs::symlink_metadata(pasta) {
        Err(e) => e.kind() == ErrorKind::NotFound,
        Ok(m) if eh_atalho(&m) => true,
        Ok(_) => fs::remove_dir_all(pasta).is_ok(),
    }
}

#[cfg(all(test, windows))]
mod testes {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    fn juncao(link: &Path, destino: &Path) {
        let ok = Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([link, destino])
            .output()
            .is_ok_and(|s| s.status.success());
        assert!(ok, "mklink /J falhou");
    }

    fn criar(pasta: &Path, nomes: &[&str]) {
        fs::create_dir_all(pasta).unwrap();
        for n in nomes {
            fs::write(pasta.join(n), "{}").unwrap();
        }
    }

    fn identificador(r: &Raizes) -> [PathBuf; 2] {
        [&r.appdata, &r.local_appdata].map(|p| p.join(IDENTIFICADOR))
    }

    #[test]
    fn apaga_as_tres_pastas_e_deixa_o_que_nao_e_do_app() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Raizes::de_teste(tmp.path()).unwrap();
        let fora = tmp.path().join("fora");
        criar(&fora, &["fica.txt"]);
        let dados = pasta_do_aviso(&r);
        criar(
            &dados,
            &[
                "aviso.json",
                "aviso.json.12.tmp",
                "historico.json",
                "historico.json.3.tmp",
                "historico.corrompido.json",
                "atualizacao.json",
                "meu.txt",
            ],
        );
        for p in identificador(&r) {
            criar(&p.join("EBWebView").join("x"), &["a"]);
            juncao(&p.join("atalho"), &fora);
        }

        assert_eq!(apagar_dados(&r), 0);

        let sobrou: Vec<_> = fs::read_dir(&dados)
            .unwrap()
            .map(|i| i.unwrap().file_name())
            .collect();
        assert_eq!(sobrou, ["meu.txt"]);
        for p in identificador(&r) {
            assert!(!p.exists());
        }
        assert!(fora.join("fica.txt").exists());

        // Sem nada de fora, a pasta "Varrebit" também sai.
        fs::remove_file(dados.join("meu.txt")).unwrap();
        assert_eq!(apagar_dados(&r), 0);
        assert!(!dados.exists());
    }

    #[test]
    fn pasta_que_e_juncao_fica_como_esta() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Raizes::de_teste(tmp.path()).unwrap();
        fs::create_dir_all(&r.appdata).unwrap();
        fs::create_dir_all(&r.local_appdata).unwrap();
        let fora = tmp.path().join("fora");
        criar(&fora, &["aviso.json", "historico.json", "outro.txt"]);
        let [a, b] = identificador(&r);
        let links = [pasta_do_aviso(&r), a, b];
        for l in &links {
            juncao(l, &fora);
        }

        assert_eq!(apagar_dados(&r), 0);

        for l in &links {
            assert!(l.exists());
        }
        assert_eq!(fs::read_dir(&fora).unwrap().count(), 3);
    }

    #[test]
    fn arquivo_do_app_preso_nao_vale_como_apagado() {
        use std::os::windows::fs::OpenOptionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let r = Raizes::de_teste(tmp.path()).unwrap();
        let dados = pasta_do_aviso(&r);
        criar(&dados, &["historico.json"]);
        let preso = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dados.join("historico.json"))
            .unwrap();

        assert_eq!(apagar_dados(&r), 1);

        drop(preso);
        assert_eq!(apagar_dados(&r), 0);
        assert!(!dados.exists());
    }

    #[test]
    fn com_administrador_nada_roda_e_o_aviso_sai() {
        let mut avisou = false;
        let codigo = na_desinstalacao(true, true, || unreachable!(), || avisou = true);
        assert_eq!(codigo, COM_ADMINISTRADOR);
        assert!(avisou);
        // Sem pedido de apagar os dados, não há do que avisar.
        let codigo = na_desinstalacao(true, false, || unreachable!(), || unreachable!());
        assert_eq!(codigo, COM_ADMINISTRADOR);
    }

    #[test]
    fn sem_administrador_apaga_e_so_avisa_se_ficou() {
        let tmp = tempfile::tempdir().unwrap();
        let r = Raizes::de_teste(tmp.path()).unwrap();
        let dados = pasta_do_aviso(&r);
        criar(&dados, &["historico.json"]);

        let codigo = na_desinstalacao(false, true, || (0, apagar_dados(&r)), || unreachable!());

        assert_eq!(codigo, 0);
        assert!(!dados.exists());
        let mut avisou = false;
        assert_eq!(
            na_desinstalacao(false, true, || (0, 1), || avisou = true),
            1
        );
        assert!(avisou);
    }

    #[test]
    fn o_sinal_e_o_que_o_desinstalador_procura() {
        let hooks = include_str!("../windows/hooks.nsh");
        assert!(hooks.contains(&format!("w \"{SINAL}\"")));
    }

    #[test]
    fn o_identificador_e_o_do_app() {
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains(&format!("\"identifier\": \"{IDENTIFICADOR}\"")));
    }
}
