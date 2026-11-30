use anyhow::Result;
use clap::{Parser, ValueEnum};
use ncm_lrc::client::ReqwestNeteaseClient;
use ncm_lrc::naming::DEFAULT_TEMPLATE;
use ncm_lrc::runner::{run_pipeline, OnExisting, RunOptions};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ExistingArg {
    Skip,
    Overwrite,
}

#[derive(Debug, Parser)]
#[command(
    name = "ncm-lrc",
    version,
    about = "Auto-fetch and merge bilingual NetEase Cloud Music lyrics (.lrc) for local albums"
)]
struct Cli {
    /// Target directory (music library root, album folder, or disc folder)
    #[arg(default_value = ".")]
    target: PathBuf,

    /// NetEase Cloud Music Cookie string (or set NETEASE_COOKIE env var)
    #[arg(long, env = "NETEASE_COOKIE")]
    cookie: Option<String>,

    /// Path to a file containing the NetEase Cookie string
    #[arg(long)]
    cookie_file: Option<PathBuf>,

    /// Strategy when target .lrc file already exists
    #[arg(long, value_enum, default_value_t = ExistingArg::Skip)]
    on_existing: ExistingArg,

    /// Filename template supporting ${id}, ${index}, ${name}, ${singer}, ${album}, $fillLength(x,pad,len)
    #[arg(long, default_value = DEFAULT_TEMPLATE)]
    template: String,

    /// Preview matched albums and output paths without writing .lrc files
    #[arg(long)]
    dry_run: bool,

    /// Write a placeholder .lrc file for instrumental / no-lyric tracks
    #[arg(long)]
    write_instrumental: bool,

    /// Polite delay between API requests in milliseconds
    #[arg(long, default_value_t = 350)]
    delay_ms: u64,
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cookie = match (cli.cookie, cli.cookie_file) {
        (Some(c), _) if !c.trim().is_empty() => Some(c),
        (_, Some(path)) => Some(fs::read_to_string(path)?),
        _ => None,
    };

    let client = ReqwestNeteaseClient::new(cookie.as_deref(), cli.delay_ms)?;
    let opts = RunOptions {
        on_existing: match cli.on_existing {
            ExistingArg::Skip => OnExisting::Skip,
            ExistingArg::Overwrite => OnExisting::Overwrite,
        },
        template: cli.template,
        dry_run: cli.dry_run,
        write_instrumental: cli.write_instrumental,
    };

    run_pipeline(&cli.target, &client, &opts);
    Ok(())
}
