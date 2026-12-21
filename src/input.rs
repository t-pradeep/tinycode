//! Reads lines that the user types.

#[cfg(unix)]
pub struct Input(rustyline::DefaultEditor);

#[cfg(unix)]
impl Input {
    pub fn new() -> Result<Self, String> {
        rustyline::DefaultEditor::new().map(Self).map_err(|e| e.to_string())
    }

    /// `None` is the end of the input. Ctrl-C gives an empty line.
    pub fn read(&mut self, prompt: &str) -> Result<Option<String>, String> {
        use rustyline::error::ReadlineError;
        match self.0.readline(prompt) {
            Ok(line) => Ok(Some(line)),
            Err(ReadlineError::Interrupted) => Ok(Some(String::new())),
            Err(ReadlineError::Eof) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn remember(&mut self, line: &str) {
        // Without history the arrow keys do less, which is no reason to stop.
        let _ = self.0.add_history_entry(line);
    }
}

/// The Windows console has line editing, history and paste built in. `rustyline` would add clipboard
/// access to the program, which security software distrusts.
#[cfg(windows)]
pub struct Input;

#[cfg(windows)]
impl Input {
    pub fn new() -> Result<Self, String> {
        Ok(Self)
    }

    /// `None` is the end of the input.
    pub fn read(&mut self, prompt: &str) -> Result<Option<String>, String> {
        use std::io::{Write, stdin, stdout};
        print!("{prompt}");
        stdout().flush().map_err(|e| e.to_string())?;
        let mut line = String::new();
        let length = stdin().read_line(&mut line).map_err(|e| e.to_string())?;
        Ok((length > 0).then_some(line))
    }

    pub fn remember(&mut self, _line: &str) {}
}
