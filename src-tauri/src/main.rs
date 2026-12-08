// Release builds open no extra console window on Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    setu_lib::run()
}
