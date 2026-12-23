//! Roda só o motor de análise, sem janela, e imprime apenas números.
//!
//! Serve para medir o tempo e para provar que o app final não aceita raiz de
//! teste. Nunca imprime nome de arquivo, pasta ou programa.

use organizador_lib::analise::analisar;
use organizador_lib::analise::raizes::raizes_do_processo;
use organizador_lib::analise::sistema::SistemaReal;
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime};

fn main() {
    // App final: este programa não aceita nenhum argumento.
    #[cfg(not(feature = "raiz-de-teste"))]
    if std::env::args().len() > 1 {
        eprintln!("argumentos nao sao aceitos");
        std::process::exit(2);
    }
    let raizes = match raizes_do_processo() {
        Ok(r) => r,
        Err(_) => {
            eprintln!("raizes indisponiveis");
            std::process::exit(2);
        }
    };
    let cancelar = AtomicBool::new(false);
    let inicio = Instant::now();
    let mut ultimo = (String::new(), Instant::now());
    let saida = analisar(&raizes, &SistemaReal, SystemTime::now(), &cancelar, |p| {
        if !ultimo.0.is_empty() {
            println!("tarefa {} ms={}", ultimo.0, ultimo.1.elapsed().as_millis());
        }
        ultimo = (p.codigo.to_string(), Instant::now());
    });
    if !ultimo.0.is_empty() {
        println!("tarefa {} ms={}", ultimo.0, ultimo.1.elapsed().as_millis());
    }
    match saida {
        Ok(s) => println!(
            "itens={} bytes={} atalhos={} sem_permissao={} total_ms={}",
            s.itens.len(),
            s.bytes,
            s.pulos.atalhos,
            s.pulos.sem_permissao,
            inicio.elapsed().as_millis()
        ),
        Err(_) => {
            println!("cancelada");
            std::process::exit(1);
        }
    }
}
