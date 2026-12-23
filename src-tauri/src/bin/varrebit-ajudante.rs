//! O ajudante com administrador. Só abre quando o app pede, faz uma ação da
//! lista fixa e fecha. Veja `varrebit_lib::ajudante`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    std::process::exit(varrebit_lib::ajudante::principal());
}
