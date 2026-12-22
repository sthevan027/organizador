//! O ajudante com administrador. Só abre quando o app pede, faz uma ação da
//! lista fixa e fecha. Veja `organizador_lib::ajudante`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    std::process::exit(organizador_lib::ajudante::principal());
}
