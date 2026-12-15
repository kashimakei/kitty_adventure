//! Desktop and web entry point. Android loads the library instead (see `lib.rs`).

// No console window behind the game on Windows (debug builds keep it, for the logs)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn window_conf() -> macroquad::window::Conf {
    kitty_mobile::window_conf()
}

#[macroquad::main(window_conf)]
async fn main() {
    kitty_mobile::run().await;
}
