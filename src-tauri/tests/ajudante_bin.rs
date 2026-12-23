//! O programa do ajudante de verdade, só com pedidos que ele RECUSA.
//! Nunca se manda um código válido aqui: seria uma ação real no Windows.

use std::process::Command;

const FORA_DA_LISTA: i32 = 2;

fn rodar(args: &[&str]) -> i32 {
    Command::new(env!("CARGO_BIN_EXE_organizador-ajudante"))
        .args(args)
        .output()
        .expect("o ajudante devia abrir")
        .status
        .code()
        .expect("o ajudante devia sair com um código")
}

#[test]
fn sem_argumentos_recusa() {
    assert_eq!(rodar(&[]), FORA_DA_LISTA);
}

#[test]
fn acao_desconhecida_recusa() {
    assert_eq!(rodar(&["--acao", "formatar"]), FORA_DA_LISTA);
    assert_eq!(rodar(&["--acao", "C:\\Windows\\System32"]), FORA_DA_LISTA);
    assert_eq!(rodar(&["--acao", ""]), FORA_DA_LISTA);
}

#[test]
fn argumento_a_mais_ou_com_outra_forma_recusa() {
    assert_eq!(rodar(&["--acao", "hibernacao", "--extra"]), FORA_DA_LISTA);
    assert_eq!(rodar(&["--acao=hibernacao"]), FORA_DA_LISTA);
    assert_eq!(rodar(&["hibernacao"]), FORA_DA_LISTA);
    assert_eq!(rodar(&["--caminho", "C:\\"]), FORA_DA_LISTA);
}
