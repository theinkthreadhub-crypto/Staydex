// Release build mein Windows par extra console window nahi khulega
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    setu_lib::run()
}
