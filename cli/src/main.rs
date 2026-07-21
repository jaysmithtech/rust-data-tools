use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "rust-tools",
    version,
    about = "A growing collection of data manipulation CLI tools"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Parse SQL files and output a table dependency DAG
    SqlDag {
        /// Directory or file containing SQL
        path: PathBuf,

        /// Output format
        #[arg(short, long, value_enum, default_value_t = DagFormat::Text)]
        format: DagFormat,
    },

    /// CSV utilities
    Csv {
        #[command(subcommand)]
        command: CsvCommand,
    },
}

#[derive(Subcommand)]
enum CsvCommand {
    /// Profile a CSV file: schema inference and per-column stats
    Stats {
        /// CSV file to profile
        path: PathBuf,

        /// Field delimiter
        #[arg(short, long, default_value = ",")]
        delimiter: char,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum DagFormat {
    Text,
    Dot,
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> rtools_core::Result<()> {
    match cli.command {
        Command::SqlDag { path, format } => {
            let graph = rtools_sql_dag::build_graph(&path)?;
            let format = match format {
                DagFormat::Text => rtools_sql_dag::OutputFormat::Text,
                DagFormat::Dot => rtools_sql_dag::OutputFormat::Dot,
            };
            print!("{}", rtools_sql_dag::render(&graph, format));
        }
        Command::Csv { command } => match command {
            CsvCommand::Stats { path, delimiter } => {
                if !delimiter.is_ascii() {
                    return Err(rtools_core::ToolError::InvalidInput(
                        "delimiter must be a single ASCII character".to_string(),
                    ));
                }
                let profiles = rtools_csv::profile_file(&path, delimiter as u8)?;
                print!("{}", rtools_csv::render_profiles(&profiles));
            }
        },
    }
    Ok(())
}
