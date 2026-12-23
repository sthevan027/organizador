//! "Apagar os dados do aplicativo" na desinstalação. O desinstalador chama o app
//! como usuário comum (`--remover-aviso --apagar-dados`): quem tem administrador
//! não apaga nada em pasta do usuário.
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
const IDENTIFICADOR: &str = "com.sthevandev.organizador";

/// Arquivos que o app cria na pasta "Organizador", além dos provisórios.
const CONHECIDOS: [&str; 3] = ["aviso.json", "historico.json", "historico.corrompido.json"];

/// O navegador embutido pode levar uns segundos para soltar os arquivos.
const TENTATIVAS: u32 = 16;

/// Apaga os dados do usuário atual. Devolve o código de saída do processo.
pub fn apagar_dados(raizes: &Raizes) -> i32 {
    apagar_conhecidos(&pasta_do_aviso(raizes));
    let pastas = [
        raizes.appdata.join(IDENTIFICADOR),
        raizes.local_appdata.join(IDENTIFICADOR),
    ];
    for _ in 0..TENTATIVAS {
        // As duas são tentadas mesmo se a primeira falhar.
        if pastas.each_ref().map(|p| apagar_pasta(p)) == [true; 2] {
            return 0;
        }
        thread::sleep(Duration::from_millis(500));
    }
    1
}

/// Na pasta "Organizador" saem só os arquivos do app; a pasta, só se esvaziar.
fn apagar_conhecidos(pasta: &Path) {
    if !fs::symlink_metadata(pasta).is_ok_and(|m| m.is_dir() && !eh_atalho(&m)) {
        return;
    }
    let Ok(itens) = fs::read_dir(pasta) else {
        return;
    };
    for item in itens.flatten() {
        if item.file_name().to_str().is_some_and(eh_do_app) {
            let _ = fs::remove_file(item.path());
        }
    }
    let _ = fs::remove_dir(pasta);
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

        // Sem nada de fora, a pasta "Organizador" também sai.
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
    fn o_identificador_e_o_do_app() {
        let conf = include_str!("../tauri.conf.json");
        assert!(conf.contains(&format!("\"identifier\": \"{IDENTIFICADOR}\"")));
    }
}
