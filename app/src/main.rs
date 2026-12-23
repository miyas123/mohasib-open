// ويندوز: بلا نافذة أوامر سوداء خلف البرنامج
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    mohasib_lib::run()
}
