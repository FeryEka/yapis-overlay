#![windows_subsystem = "windows"]

mod jendela;
mod jendela_chat;
mod jendela_setelan;
mod suara;
mod tray;

fn main() {
    if let Err(salah) = jendela::jalankan() {
        jendela::beri_tahu(&format!("Yapis Overlay berhenti karena masalah: {salah}"));
    }
}
