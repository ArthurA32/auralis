#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Aguarda processo antigo encerrar e liberar o mutex de instancia unica apos auto-update
    if std::env::args().any(|a| a == "--after-update") {
        std::thread::sleep(std::time::Duration::from_millis(650));
    }
    jbl_desktop::run();
}
