//! O que a atualização exige da configuração.

/// Chave só de desenvolvimento: a parte privada não existe mais.
const CHAVE_DE_TESTE: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEUwM0Y3MkI2ODlFQTIyNzYKUldSMkl1cUp0bkkvNEVpN3JUVHRaeUtFbHp4S1NaNVI5ZzJzdVc0dnM4YkVjeXB3ZVZ1VTh5QkkK";

fn configuracao() -> serde_json::Value {
    serde_json::from_str(include_str!("../tauri.conf.json")).expect("JSON válido")
}

#[test]
fn a_atualizacao_so_aceita_versao_maior_assinada_e_por_https() {
    let c = configuracao();
    let atualizador = &c["plugins"]["updater"];
    assert_eq!(atualizador["requireSignedVersion"], true);
    assert_eq!(atualizador["allowDowngrades"], false);
    assert_eq!(c["bundle"]["windows"]["allowDowngrades"], false);
    assert!(atualizador
        .get("dangerousInsecureTransportProtocol")
        .is_none());
    let enderecos = atualizador["endpoints"].as_array().expect("endpoints");
    assert_eq!(
        enderecos,
        &["https://github.com/sthevan027/organizador/releases/latest/download/latest.json"]
    );
    // A chave privada não entra na compilação: a assinatura é um passo à parte.
    assert!(c["bundle"].get("createUpdaterArtifacts").is_none());
}

/// A publicação roda com `cargo test --test publicacao -- --ignored`.
#[test]
#[ignore = "só na publicação"]
fn a_chave_publica_nao_e_a_de_teste() {
    let chave = configuracao()["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("pubkey")
        .to_string();
    assert!(!chave.is_empty());
    assert_ne!(
        chave, CHAVE_DE_TESTE,
        "troque pela chave pública definitiva"
    );
}
