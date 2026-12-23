//! A versão precisa ser a mesma no Cargo.toml, no tauri.conf.json e no
//! package.json: o instalador e a atualização leem arquivos diferentes.

fn versao_de(json: &str) -> String {
    let valor: serde_json::Value = serde_json::from_str(json).expect("JSON válido");
    valor["version"]
        .as_str()
        .expect("campo version")
        .to_string()
}

#[test]
fn a_versao_e_a_mesma_nos_tres_lugares() {
    let cargo = env!("CARGO_PKG_VERSION");
    assert_eq!(versao_de(include_str!("../tauri.conf.json")), cargo);
    assert_eq!(versao_de(include_str!("../../package.json")), cargo);
    // O endereço "releases/latest" do GitHub ignora pré-versões.
    assert!(
        cargo.split('.').count() == 3 && cargo.chars().all(|c| c.is_ascii_digit() || c == '.'),
        "a versão publicada precisa ser X.Y.Z: {cargo}"
    );
}
