//! A small coding agent for the terminal.

mod config;
mod input;
mod tools;

use std::{
    env,
    io::{Write, stdout},
    path::Path,
    process::ExitCode,
};

use anthropic::{
    Client, ClientBuilder,
    error::RequestError,
    types::beta::{
        AnthropicBeta,
        messages::{
            BetaCacheControl, BetaContentBlock, BetaContentBlockDelta, BetaFallbacksParam, BetaMessage,
            BetaMessageParam, BetaMessageStreamEvent, BetaOutputConfig, BetaStopReason, BetaThinkingConfigAdaptive,
            BetaThinkingDisplayMode, BetaToolBash20250124, BetaToolResultBlockParam, BetaToolTextEditor20250728,
            BetaToolUseBlock, MessageCreateParams,
        },
    },
};
use config::{Config, MODELS, Model, find_model};
use input::Input;
use tools::Approve;

// The classic Windows console prints color codes as text, so leave them out there.
const COLORS: [&str; 3] = if cfg!(windows) {
    [""; 3]
} else {
    ["\x1b[2m", "\x1b[33m", "\x1b[0m"]
};
const DIM: &str = COLORS[0];
const YELLOW: &str = COLORS[1];
const RESET: &str = COLORS[2];
const HELP: &str = "\
tinycode: a small coding agent that works in the current folder

  tinycode                      start a chat
  tinycode \"a task\"             do one task and exit
  tinycode --model NAME ...     use opus, sonnet, haiku or fable
  tinycode --config             set your API key and usual model

In a chat: /model shows or switches the model, /clear forgets the chat, /exit leaves,
and Ctrl-C stops Claude.";

fn system_prompt(root: &Path) -> String {
    let shell = if cfg!(windows) {
        " The bash tool is Git Bash: write its paths with forward slashes, relative to the project folder."
    } else {
        ""
    };
    format!(
        "You are a coding agent in the user's terminal, working on {} in the project folder {}. \
Use the tools to read, change and run code there.{shell}

Language: in an existing project, use its language, libraries and conventions. For new code, use the \
language the user names. If they name none, pick the one that fits the job best (its speed and memory \
needs, the platform, and what is installed here), and give the reason in one sentence.

Code: write the simplest correct code, with algorithms and data structures that suit the input size. \
Prefer the standard library to a new dependency. Don't make code harder to read for a speed gain that \
doesn't matter; when speed is the goal, measure before and after. Run the code or its tests before you \
say that it works, and say what you did not check.

Replies go to a plain terminal: keep them short and light on Markdown.",
        env::consts::OS,
        root.display()
    )
}

fn new_chat(root: &Path, model: &Model) -> MessageCreateParams {
    let mut chat = MessageCreateParams::new(model.id, Vec::<BetaMessageParam>::new(), 128_000)
        .system(system_prompt(root))
        .add_tool(BetaToolBash20250124::new())
        .add_tool(BetaToolTextEditor20250728::new())
        // Each request resends the chat; the cache makes the repeated part cheap and fast.
        .cache_control(BetaCacheControl::ephemeral())
        // If a safety classifier declines a request, another model answers it.
        .fallbacks(BetaFallbacksParam::Default);
    set_model(&mut chat, model);
    chat
}

fn set_model(chat: &mut MessageCreateParams, model: &Model) {
    let mut thinking = BetaThinkingConfigAdaptive::new();
    let mut betas = vec![AnthropicBeta::ServerSideFallback2026_07_01];
    if model.updates {
        thinking = thinking.display(BetaThinkingDisplayMode::Updates);
        betas.push(AnthropicBeta::ThinkingDisplayUpdates2026_08_18);
    }
    chat.model = model.id.into();
    chat.output_config = Some(BetaOutputConfig::new().effort(model.effort.clone()));
    chat.thinking = Some(thinking.into());
    chat.betas = Some(betas);
}

/// Makes control, invisible and text-reordering characters visible, so that text from the model
/// cannot disguise a command.
fn clean(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' | '\t' => c,
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' => '\u{FFFD}',
            c if c.is_control() => '\u{FFFD}',
            c => c,
        })
        .collect()
}

/// Prepares a reply to be sent back with the next request.
fn tidy(reply: &mut BetaMessage) {
    // Reasoning and tool calls before a fallback came from the model that declined.
    let fallback = reply
        .content
        .iter()
        .rposition(|block| block.kind() == "fallback")
        .unwrap_or(0);
    let mut index = 0;
    reply.content.retain(|block| {
        let stale = index < fallback && !matches!(block.kind(), "text" | "fallback");
        index += 1;
        // The API rejects empty text.
        !stale && !matches!(block, BetaContentBlock::Text(text) if text.text.is_empty())
    });
}

async fn run_tool(root: &Path, call: &BetaToolUseBlock, approve: &mut Approve<'_>) -> BetaToolResultBlockParam {
    let result = match call.name.as_str() {
        "bash" => match call.parse_input() {
            Ok(input) => tools::bash(root, input, approve).await,
            Err(e) => Err(e.to_string()),
        },
        "str_replace_based_edit_tool" => match call.parse_input() {
            Ok(input) => tools::edit(root, input, approve),
            Err(e) => Err(e.to_string()),
        },
        name => Err(format!("unknown tool: {name}")),
    };
    match result {
        Ok(text) => call.result(text),
        Err(text) => call.error_result(text),
    }
}

/// Sends the chat and runs the tools Claude asks for, until it has its answer. After an error the
/// chat is still valid, so the user can carry on.
async fn answer(
    client: &Client,
    chat: &mut MessageCreateParams,
    root: &Path,
    approve: &mut Approve<'_>,
) -> anthropic::Result<()> {
    loop {
        let mut stream = client.beta().messages().create_stream(&*chat).accumulate().await?;
        let mut mid_line = false;
        while let Some(event) = stream.try_next().await? {
            match &event {
                BetaMessageStreamEvent::ContentBlockDelta(event) => match &event.delta {
                    BetaContentBlockDelta::Text(delta) => {
                        print!("{}", clean(&delta.text));
                        mid_line = true;
                    }
                    // Hidden reasoning arrives as empty text.
                    BetaContentBlockDelta::Thinking(delta) if !delta.thinking.is_empty() => {
                        print!("{DIM}{}{RESET}", clean(&delta.thinking));
                        mid_line = true;
                    }
                    _ => {}
                },
                BetaMessageStreamEvent::ContentBlockStop(_) if mid_line => {
                    println!();
                    mid_line = false;
                }
                _ => {}
            }
            stdout().flush()?;
        }
        let mut reply = stream.final_message().await?;
        let usage = &reply.usage;
        eprintln!(
            "{DIM}[{} new, {} cached, {} out]{RESET}",
            usage.input_tokens + usage.cache_creation_input_tokens.unwrap_or(0),
            usage.cache_read_input_tokens.unwrap_or(0),
            usage.output_tokens
        );
        tidy(&mut reply);

        match reply.stop_reason {
            Some(BetaStopReason::ToolUse) => {
                let mut results = Vec::new();
                for call in reply.tool_uses() {
                    results.push(run_tool(root, call, approve).await);
                }
                chat.messages.push(reply.into());
                chat.messages.push(BetaMessageParam::user(results));
            }
            Some(BetaStopReason::PauseTurn) => chat.messages.push(reply.into()),
            Some(BetaStopReason::EndTurn) => {
                if !reply.content.is_empty() {
                    chat.messages.push(reply.into());
                }
                return Ok(());
            }
            // A tool call can be incomplete here, so run none and leave the reply out.
            ref other => {
                let reason = other.as_ref().map_or("no reason", |reason| reason.as_str());
                eprintln!("[stopped early: {reason}; this reply was not kept]");
                return Ok(());
            }
        }
    }
}

#[derive(Debug, Default, PartialEq)]
struct Args {
    help: bool,
    config: bool,
    model: Option<&'static Model>,
    task: String,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut args = args.peekable();
    // Options come first, so a task can contain words that start with a dash.
    while let Some(option) = args.next_if(|arg| arg.starts_with('-')) {
        match option.as_str() {
            "-h" | "--help" => parsed.help = true,
            "--config" => parsed.config = true,
            "-m" | "--model" => parsed.model = Some(find_model(&args.next().unwrap_or_default())?),
            _ => return Err(format!("unknown option: {option}\n\n{HELP}")),
        }
    }
    parsed.task = args.collect::<Vec<_>>().join(" ");
    Ok(parsed)
}

fn connect(config: Config) -> Result<Client, anthropic::ConfigError> {
    let is_set = |name| env::var(name).is_ok_and(|value| !value.trim().is_empty());
    let client = ClientBuilder::from_env();
    match config.api_key {
        // A key in the environment wins over the settings file.
        Some(key) if !is_set("ANTHROPIC_API_KEY") && !is_set("ANTHROPIC_AUTH_TOKEN") => client.api_key(key),
        _ => client,
    }
    .build()
}

fn explain(error: &anthropic::Error) -> String {
    match error {
        anthropic::Error::Request(RequestError::MissingCredentials { .. }) => {
            "no API key yet: run `tinycode --config` and put your key in the file that opens".into()
        }
        _ => error.to_string(),
    }
}

async fn run() -> Result<(), String> {
    let args = parse_args(env::args().skip(1))?;
    if args.help {
        println!("{HELP}");
        return Ok(());
    }
    if args.config {
        return config::open();
    }
    let config = config::load()?;
    let mut model = args.model.or(config.model).unwrap_or(&MODELS[0]);
    let client = connect(config).map_err(|e| e.to_string())?;
    let root = env::current_dir().map_err(|e| e.to_string())?;
    let mut input = Input::new()?;
    let mut chat = new_chat(&root, model);
    let mut always = false;

    let mut ask = |input: &mut Input, action: &str, always_ask: bool| {
        println!("{YELLOW}{}{RESET}", clean(action).trim_end());
        if always && !always_ask {
            return true;
        }
        let choices = if always_ask {
            "[y/N] "
        } else {
            "[y/N/a = always, until you exit] "
        };
        match input.read(choices).ok().flatten().as_deref().map(str::trim) {
            Some("y" | "Y") => true,
            Some("a" | "A") if !always_ask => {
                always = true;
                true
            }
            _ => false,
        }
    };

    if !args.task.is_empty() {
        chat.messages.push(BetaMessageParam::user(args.task));
        let mut approve = |action: &str, always_ask: bool| ask(&mut input, action, always_ask);
        return tokio::select! {
            result = answer(&client, &mut chat, &root, &mut approve) => {
                result.map_err(|e| explain(&e))
            }
            _ = tokio::signal::ctrl_c() => Err("stopped".into()),
        };
    }

    println!("tinycode in {} ({}). /model, /clear, /exit", root.display(), model.name);
    loop {
        let Some(line) = input.read("> ")? else {
            return Ok(());
        };
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        input.remember(text);
        match text.split_once(char::is_whitespace).unwrap_or((text, "")) {
            ("/exit", _) => return Ok(()),
            ("/clear", _) => {
                chat = new_chat(&root, model);
                continue;
            }
            ("/model", "") => {
                println!("{}Switch with /model NAME", config::model_list(Some(model)));
                continue;
            }
            ("/model", name) => {
                match find_model(name.trim()) {
                    Ok(found) => {
                        model = found;
                        set_model(&mut chat, model);
                        println!("Now using {}.", model.name);
                    }
                    Err(e) => println!("{e}"),
                }
                continue;
            }
            _ => chat.messages.push(BetaMessageParam::user(text)),
        }
        // `answer` adds to the chat only in complete steps, so it is safe to stop it anywhere.
        let mut approve = |action: &str, always_ask: bool| ask(&mut input, action, always_ask);
        let stopped = tokio::select! {
            result = answer(&client, &mut chat, &root, &mut approve) => {
                if let Err(e) = result {
                    eprintln!("error: {}", explain(&e));
                }
                false
            }
            _ = tokio::signal::ctrl_c() => true,
        };
        if stopped {
            println!("\n[stopped]");
            chat.messages.push(BetaMessageParam::user(
                "[The user stopped you here. A step may be partly done.]",
            ));
        }
    }
}

// One thread is enough: the program only waits for the network, a command or the user.
#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anthropic::{transport::mock::MockHttpClient, types::beta::messages::BetaToolUseBlockParam};
    use serde_json::json;

    #[tokio::test]
    async fn runs_tools_and_sends_the_results_back() {
        let root = env::temp_dir().join(format!("tinycode-loop-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let root = root.canonicalize().unwrap();
        let call =
            |id: &str, name: &str, input| BetaToolUseBlockParam::builder().id(id).name(name).input(input).build();
        let api = MockHttpClient::new();
        api.push_message_stream(BetaMessage::mock([
            call(
                "t1",
                "str_replace_based_edit_tool",
                json!({"command": "create", "path": "a.txt", "file_text": "hi"}),
            ),
            call("t2", "bash", json!({"command": "cat a.txt"})),
            call(
                "t3",
                "str_replace_based_edit_tool",
                json!({"command": "view", "path": "/etc/passwd"}),
            ),
            call("t4", "bash", json!({"command": 5})),
        ]));
        api.push_message_stream(BetaMessage::mock("Done."));

        let mut chat = new_chat(&root, &MODELS[0]);
        chat.messages.push(BetaMessageParam::user("go"));
        answer(&api.client(), &mut chat, &root, &mut |_, _| true).await.unwrap();

        // The question, the calls, the results and the answer.
        assert_eq!(chat.messages.len(), 4);
        let sent = api.last_request().json();
        let results = sent["messages"][2]["content"].as_array().unwrap().clone();
        assert_eq!(results.len(), 4);
        assert!(results[1].to_string().contains("hi"));
        assert_eq!(results[2]["is_error"], true);
        assert_eq!(results[3]["is_error"], true);
        assert_eq!(sent["output_config"]["effort"], "medium");
        assert_eq!(sent["thinking"]["display"], "updates");
        assert_eq!(sent["fallbacks"], "default");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn drops_what_a_declining_model_left_unfinished() {
        let mut reply: BetaMessage = serde_json::from_value(json!({
            "id": "m", "type": "message", "role": "assistant", "model": "m",
            "stop_reason": "end_turn", "stop_sequence": null,
            "usage": {"input_tokens": 0, "output_tokens": 0},
            "content": [
                {"type": "thinking", "thinking": "", "signature": "s"},
                {"type": "text", "text": "partial"},
                {"type": "tool_use", "id": "t", "name": "bash", "input": {}},
                {"type": "fallback", "from": {"model": "a"}, "to": {"model": "b"},
                 "trigger": {"type": "refusal", "category": null}},
                {"type": "text", "text": ""},
                {"type": "text", "text": "rest"}
            ]
        }))
        .unwrap();
        tidy(&mut reply);
        let kinds: Vec<_> = reply.content.iter().map(|block| block.kind()).collect();
        assert_eq!(kinds, ["text", "fallback", "text"]);
    }

    #[test]
    fn switching_the_model_keeps_the_chat() {
        let mut chat = new_chat(Path::new("/"), &MODELS[0]);
        chat.messages.push(BetaMessageParam::user("hi"));
        set_model(&mut chat, find_model("haiku").unwrap());
        let sent = serde_json::to_value(&chat).unwrap();
        assert_eq!(sent["model"], "claude-haiku-5-5");
        assert_eq!(sent["messages"].as_array().unwrap().len(), 1);
        // Haiku has no progress updates.
        assert!(sent["thinking"].get("display").is_none());
        assert_eq!(chat.betas.unwrap().len(), 1);
    }

    #[test]
    fn reads_arguments() {
        let parse = |args: &[&str]| parse_args(args.iter().map(|arg| arg.to_string()));
        let args = parse(&["--model", "haiku", "fix", "the", "-v", "flag"]).unwrap();
        assert_eq!((args.model.unwrap().name, &*args.task), ("haiku", "fix the -v flag"));
        assert_eq!(parse(&[]).unwrap(), Args::default());
        for bad in [&["--version"][..], &["--model"], &["--model", "gpt"]] {
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn hides_no_part_of_a_command() {
        assert_eq!(clean("rm x\r\x1b[2Kls\n"), "rm x\u{FFFD}\u{FFFD}[2Kls\n");
        assert_eq!(clean("a\u{202E}b\u{200B}c é 日本"), "a\u{FFFD}b\u{FFFD}c é 日本");
    }
}
