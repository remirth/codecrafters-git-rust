mod command;
use codecrafters_git::init;

use crate::command::Command;
#[allow(unused_imports)]
use std::env;

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(Command::from).expect("Missing command!");

    match cmd {
        Command::Init => {
            if let Err(e) = init() {
                eprintln!("Failed to init! Reason: {}", e)
            }
        }
        Command::Unknown => {
            println!(
                "unknown command: {}",
                args.get(1).unwrap_or(&String::from(""))
            );
        }
    }
}
