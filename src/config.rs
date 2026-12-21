//! The models to choose from, and the settings file in the user's home folder.

use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::Command,
};

use anthropic::types::beta::messages::BetaEffortLevel;

pub const FILE_NAME: &str = ".tinycode.conf";
const TEMPLATE: &str = "\
# tinycode settings. Lines that start with # are ignored.

# opus, sonnet, haiku or fable
model = opus

# Your key from https://platform.claude.com. Keep this file private.
# Commands that you let Claude run can read it.
api_key =
";

#[derive(Debug, PartialEq)]
pub struct Model {
    pub name: &'static str,
    pub id: &'static str,
    about: &'static str,
    /// The level that Anthropic suggests starting with for coding agents.
    pub effort: BetaEffortLevel,
    /// Whether notes between tool calls come as thinking blocks, which have to be requested.
    pub updates: bool,
}

pub const MODELS: [Model; 4] = [
    Model {
        name: "opus",
        id: "claude-opus-5-5",
        about: "best for most coding (default)",
        effort: BetaEffortLevel::Medium,
        updates: true,
    },
    Model {
        name: "sonnet",
        id: "claude-sonnet-5-5",
        about: "faster, about half the price of opus",
        effort: BetaEffortLevel::Medium,
        updates: true,
    },
    Model {
        name: "haiku",
        id: "claude-haiku-5-5",
        about: "fastest and by far the cheapest, for simple tasks",
        effort: BetaEffortLevel::Medium,
        updates: false,
    },
    Model {
        name: "fable",
        id: "claude-fable-5-2",
        about: "most capable, about twice the price of opus",
        effort: BetaEffortLevel::High,
        updates: true,
    },
];

pub fn find_model(name: &str) -> Result<&'static Model, String> {
    MODELS
        .iter()
        .find(|model| model.name.eq_ignore_ascii_case(name) || model.id == name)
        .ok_or_else(|| format!("unknown model: {name}\n{}", model_list(None)))
}

pub fn model_list(current: Option<&Model>) -> String {
    MODELS
        .iter()
        .map(|model| {
            let mark = if current == Some(model) { '*' } else { ' ' };
            format!("{mark} {:<7} {}\n", model.name, model.about)
        })
        .collect()
}

#[derive(Default)]
pub struct Config {
    pub model: Option<&'static Model>,
    pub api_key: Option<String>,
}

fn parse(text: &str) -> Result<Config, String> {
    let mut config = Config::default();
    // Some Windows editors put an invisible mark at the start of a file.
    for line in text.trim_start_matches('\u{FEFF}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Errors leave out the line itself, because it can hold the key.
        let (name, value) = line.split_once('=').ok_or("every line needs the form `name = value`")?;
        match (name.trim(), value.trim().trim_matches('"')) {
            ("model" | "api_key", "") => {}
            ("model", value) => {
                config.model = Some(find_model(value).map_err(|_| "`model` must be opus, sonnet, haiku or fable")?)
            }
            ("api_key", value) => config.api_key = Some(value.into()),
            _ => return Err("only `model` and `api_key` can be set".into()),
        }
    }
    Ok(config)
}

fn path() -> Result<PathBuf, String> {
    Ok(env::home_dir().ok_or("cannot find your home folder")?.join(FILE_NAME))
}

pub fn load() -> Result<Config, String> {
    let path = path()?;
    match fs::read_to_string(&path) {
        Ok(text) => parse(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Creates the settings file if there is none, and opens it in a text editor.
pub fn open() -> Result<(), String> {
    let path = path()?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    match options
        .open(&path)
        .and_then(|mut file| file.write_all(TEMPLATE.as_bytes()))
    {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(format!("{}: {e}", path.display())),
        _ => {}
    }
    println!("Settings file: {}", path.display());
    let editor: &[&str] = match env::consts::OS {
        "windows" => &["notepad"],
        "macos" => &["open", "-t"],
        _ => return Ok(()),
    };
    Command::new(editor[0])
        .args(&editor[1..])
        .arg(&path)
        .spawn()
        .map_err(|e| format!("cannot open an editor ({e}); open the file yourself"))?;
    println!("Edit it, save it, then run tinycode again.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_settings() {
        let config = parse("\u{FEFF}# hi\r\n\r\nmodel = Haiku\r\napi_key = \"sk=1\"\r\n").unwrap();
        assert_eq!(config.model.unwrap().id, "claude-haiku-5-5");
        assert_eq!(config.api_key.unwrap(), "sk=1");

        let config = parse(TEMPLATE).unwrap();
        assert_eq!(config.model, Some(&MODELS[0]));
        assert!(config.api_key.is_none());
    }

    #[test]
    fn explains_bad_settings_without_showing_the_key() {
        for bad in ["sk-secret", "apikey = sk-secret", "model = sk-secret"] {
            assert!(!parse(bad).err().unwrap().contains("sk-secret"));
        }
        assert!(parse("model = gpt").err().unwrap().contains("sonnet"));
    }
}
