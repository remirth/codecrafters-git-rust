pub enum Command {
    Init,
    Unknown,
}

impl From<&str> for Command {
    fn from(value: &str) -> Self {
        match value {
            "init" => Command::Init,
            _ => Command::Unknown,
        }
    }
}

impl From<&String> for Command {
    fn from(value: &String) -> Self {
        Command::from(value.as_str())
    }
}
