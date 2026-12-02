//! CLI `laboitepdf` : expose chaque outil de `pdf-core`, avec le même code
//! que l'application.
//!
//! ```text
//! laboitepdf tools
//! laboitepdf info document.pdf
//! laboitepdf rotate --options '{"angle":"90"}' -o sortie/ a.pdf b.pdf
//! laboitepdf run flux.json -o sortie/ *.pdf
//! ```

use std::io::{BufRead, IsTerminal};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{mpsc, Arc, Mutex};

use clap::{Parser, Subcommand};
use pdf_core::jobs::{JobEvent, JobQueue, JobRequest};
use pdf_core::output::OutputSettings;
use pdf_core::secret::Password;
use pdf_core::tools;
use pdf_core::workspace::TempWorkspace;
use pdf_core::{document, Error, InputFile};

#[derive(Parser)]
#[command(
    name = "laboitepdf",
    version,
    about = "La Boîte PDF en ligne de commande, 100 % locale"
)]
struct Cli {
    /// Sortie JSON (une ligne par événement) au lieu du texte.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Liste les outils disponibles et leurs options par défaut.
    Tools,
    /// Affiche les informations d'un PDF.
    Info {
        file: PathBuf,
        /// Lit le mot de passe sur l'entrée standard (jamais en argument).
        #[arg(long)]
        password_stdin: bool,
    },
    /// Exécute un flux de travail exporté : `laboitepdf run flux.json [options] fichiers…`
    Run {
        flow: PathBuf,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        rest: Vec<String>,
    },
    /// Exécute un outil : `laboitepdf <outil> [options] fichiers…`
    #[command(external_subcommand)]
    Tool(Vec<String>),
}

#[derive(Parser)]
#[command(no_binary_name = true)]
struct ToolArgs {
    /// Options de l'outil, en JSON.
    #[arg(long, conflicts_with = "options_file")]
    options: Option<String>,
    /// Fichier JSON contenant les options de l'outil.
    #[arg(long)]
    options_file: Option<PathBuf>,
    /// Dossier de sortie (par défaut : à côté de chaque original).
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Suffixe des fichiers produits (par défaut : celui de l'outil).
    #[arg(long)]
    suffix: Option<String>,
    /// Plusieurs fichiers produits par document : une archive ZIP.
    #[arg(long)]
    zip: bool,
    /// Lit le mot de passe des fichiers sur l'entrée standard.
    #[arg(long)]
    password_stdin: bool,
    /// Nombre de fichiers traités en parallèle (0 = un par cœur).
    #[arg(short, long, default_value_t = 0)]
    jobs: usize,
    #[arg(required = true)]
    files: Vec<PathBuf>,
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_env("LABOITEPDF_LOG"))
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    let result = match cli.command {
        Command::Tools => list_tools(cli.json),
        Command::Info {
            file,
            password_stdin,
        } => info(file, password_stdin, cli.json),
        Command::Tool(args) => run_tool(args, cli.json),
        Command::Run { flow, rest } => run_flow(&flow, &rest, cli.json),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            report_error(&e, cli.json);
            ExitCode::from(2)
        }
    }
}

fn report_error(e: &Error, json: bool) {
    if json {
        let payload = pdf_core::error::ErrorPayload::from(e);
        println!(
            "{}",
            serde_json::json!({ "type": "error", "error": payload })
        );
    } else {
        eprintln!("erreur : {e}");
    }
}

fn read_password() -> Result<Password, Error> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprint!("Mot de passe : ");
    }
    let mut line = String::new();
    stdin
        .lock()
        .read_line(&mut line)
        .map_err(|e| Error::io("<stdin>", e))?;
    let pw = Password::new(line.trim_end_matches(['\r', '\n']));
    zeroize::Zeroize::zeroize(&mut line);
    Ok(pw)
}

fn list_tools(json: bool) -> Result<ExitCode, Error> {
    for tool in tools::registry() {
        let meta = tool.meta();
        if json {
            println!(
                "{}",
                serde_json::json!({ "tool": meta, "default_options": tool.default_options() })
            );
        } else {
            println!("{:<12} {}", meta.id, tool.default_options());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn info(file: PathBuf, password_stdin: bool, json: bool) -> Result<ExitCode, Error> {
    let mut input = InputFile::new(file);
    if password_stdin {
        input = input.with_password(read_password()?);
    }
    let info = document::inspect(&input)?;
    if json {
        println!("{}", serde_json::json!({ "type": "info", "info": info }));
    } else {
        println!("pages      : {}", info.page_count);
        println!("version    : PDF {}", info.version);
        println!(
            "chiffré    : {}",
            if info.encrypted { "oui" } else { "non" }
        );
        println!(
            "formulaire : {}",
            if info.has_acroform { "oui" } else { "non" }
        );
        println!(
            "signature  : {}",
            if info.has_digital_signature {
                "oui (numérique)"
            } else {
                "non"
            }
        );
    }
    Ok(ExitCode::SUCCESS)
}

/// `laboitepdf run flux.json fichiers…` : le flux est l'outil `workflow`.
fn run_flow(flow: &std::path::Path, rest: &[String], json: bool) -> Result<ExitCode, Error> {
    let text = std::fs::read_to_string(flow).map_err(|e| Error::io(flow, e))?;
    let workflow = pdf_core::workflow::WorkflowFile::parse(&text)?;
    let options = serde_json::to_value(&workflow).map_err(|e| Error::Internal(e.to_string()))?;
    let parsed = match ToolArgs::try_parse_from(rest) {
        Ok(p) => p,
        Err(e) => {
            let _ = e.print();
            return Ok(ExitCode::from(2));
        }
    };
    if parsed.options.is_some() || parsed.options_file.is_some() {
        return Err(Error::InvalidOptions(
            "les options viennent du fichier de flux".into(),
        ));
    }
    let tool = tools::find("workflow").ok_or_else(|| Error::UnknownTool("workflow".into()))?;
    execute(tool, options, &parsed, json)
}

fn run_tool(args: Vec<String>, json: bool) -> Result<ExitCode, Error> {
    let Some((id, rest)) = args.split_first() else {
        return Err(Error::UnknownTool(String::new()));
    };
    let tool = tools::find(id).ok_or_else(|| Error::UnknownTool(id.clone()))?;
    let parsed = match ToolArgs::try_parse_from(rest) {
        Ok(p) => p,
        Err(e) => {
            let _ = e.print();
            return Ok(ExitCode::from(2));
        }
    };

    let options: serde_json::Value = match (&parsed.options, &parsed.options_file) {
        (Some(s), _) => {
            serde_json::from_str(s).map_err(|e| Error::InvalidOptions(e.to_string()))?
        }
        (None, Some(f)) => {
            let text = std::fs::read_to_string(f).map_err(|e| Error::io(f, e))?;
            serde_json::from_str(&text).map_err(|e| Error::InvalidOptions(e.to_string()))?
        }
        (None, None) => serde_json::Value::Null,
    };
    execute(tool, options, &parsed, json)
}

fn execute(
    tool: Arc<dyn pdf_core::tool::DynTool>,
    options: serde_json::Value,
    parsed: &ToolArgs,
    json: bool,
) -> Result<ExitCode, Error> {
    let password = if parsed.password_stdin {
        Some(read_password()?)
    } else {
        None
    };
    let inputs: Vec<InputFile> = parsed
        .files
        .iter()
        .map(|p| InputFile {
            path: p.clone(),
            password: password.clone(),
        })
        .collect();

    let queue = JobQueue::new(TempWorkspace::new(None)?, parsed.jobs)?;
    let (tx, rx) = mpsc::channel::<JobEvent>();
    let tx = Mutex::new(tx);
    let sink = Arc::new(move |e: JobEvent| {
        if let Ok(tx) = tx.lock() {
            let _ = tx.send(e);
        }
    });
    queue.submit(
        JobRequest {
            tool,
            inputs,
            options,
            output: OutputSettings {
                dir: parsed.output.clone(),
                suffix: parsed.suffix.clone(),
                zip: parsed.zip,
                keep_protection: true,
            },
        },
        sink,
    )?;

    let mut failed = 0;
    for event in rx {
        if json {
            println!("{}", serde_json::to_string(&event).unwrap_or_default());
        }
        match event {
            JobEvent::TaskSucceeded {
                task,
                outputs,
                warnings,
                ..
            } if !json => {
                let source = parsed
                    .files
                    .get(task)
                    .map_or_else(String::new, |f| f.display().to_string());
                for out in outputs {
                    println!("✓ {source} → {}", out.display());
                }
                for w in warnings {
                    eprintln!("  avertissement : {w}");
                }
            }
            JobEvent::TaskFailed { task, error, .. } => {
                failed += 1;
                if !json {
                    let source = parsed
                        .files
                        .get(task)
                        .map_or_else(String::new, |f| f.display().to_string());
                    eprintln!("✗ {source} : {}", error.message);
                }
            }
            JobEvent::JobFinished { .. } => break,
            _ => {}
        }
    }
    Ok(if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}
