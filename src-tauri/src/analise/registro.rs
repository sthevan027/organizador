//! Registro (log) do motor. Só códigos e números: nunca nome de arquivo,
//! pasta, programa nem nome do usuário. Vai para a saída de erro.

/// Escreve uma linha. `evento` e `campos` vêm do código do app, nunca do disco.
pub fn linha(evento: &str, campos: &[(&str, u64)]) {
    let mut texto = format!("[analise] {evento}");
    for (nome, valor) in campos {
        texto.push_str(&format!(" {nome}={valor}"));
    }
    #[cfg(test)]
    capturar(&texto);
    eprintln!("{texto}");
}

#[cfg(test)]
static CAPTURA: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn capturar(texto: &str) {
    if let Ok(mut v) = CAPTURA.lock() {
        v.push(texto.to_string());
    }
}

/// Tudo que foi registrado desde o início dos testes (só nos testes).
#[cfg(test)]
pub fn capturado() -> Vec<String> {
    CAPTURA.lock().map(|v| v.clone()).unwrap_or_default()
}
