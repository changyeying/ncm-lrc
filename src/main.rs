use anyhow::Result;
use clap::{Parser, ValueEnum};
use ncm_lrc::client::ReqwestNeteaseClient;
use ncm_lrc::naming::DEFAULT_TEMPLATE;
use ncm_lrc::runner::{run_link, run_pipeline, OnExisting, RunOptions};
use ncm_lrc::url::{looks_like_url, parse_netease_url, NeteaseResource};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum ExistingArg {
    Skip,
    Overwrite,
}

#[derive(Debug, Parser)]
#[command(
    name = "ncm-lrc",
    version,
    about = "Auto-fetch and merge bilingual NetEase Cloud Music lyrics (.lrc) for local albums",
    after_help = "Examples:\n  ncm-lrc                          # scan current album / disc folder\n  ncm-lrc ~/Music/Catch --dry-run  # scan a music library\n  ncm-lrc 'https://music.163.com/#/song?id=186016'\n  ncm-lrc 'https://music.163.com/#/album?id=34209' --out ./lyrics"
)]
struct Cli {
    /// Target directory (music library root, album folder, disc folder) or a NetEase song/album URL
    #[arg(default_value = ".")]
    target: String,

    /// Output directory used when TARGET is a NetEase URL (defaults to current directory)
    #[arg(long)]
    out: Option<PathBuf>,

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
    #[arg(long)]
    template: Option<String>,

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
    let on_existing = match cli.on_existing {
        ExistingArg::Skip => OnExisting::Skip,
        ExistingArg::Overwrite => OnExisting::Overwrite,
    };

    if looks_like_url(&cli.target) {
        let resource = parse_netease_url(&cli.target)?;
        // 单曲默认只输出「歌名.lrc」，专辑沿用带序号的默认模板
        let template = cli.template.clone().unwrap_or_else(|| match resource {
            NeteaseResource::Song(_) => "${name}".to_string(),
            NeteaseResource::Album(_) => DEFAULT_TEMPLATE.to_string(),
        });
        let opts = RunOptions {
            on_existing,
            template,
            dry_run: cli.dry_run,
            write_instrumental: cli.write_instrumental,
        };
        let out_dir = cli.out.unwrap_or_else(|| PathBuf::from("."));
        run_link(&resource, &out_dir, &client, &opts);
    } else {
        let opts = RunOptions {
            on_existing,
            template: cli.template.unwrap_or_else(|| DEFAULT_TEMPLATE.to_string()),
            dry_run: cli.dry_run,
            write_instrumental: cli.write_instrumental,
        };
        run_pipeline(Path::new(&cli.target), &client, &opts);
    }

    Ok(())
}
