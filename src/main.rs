//! nekozame-seek: a TUI for Soulseek, meant for servers and high-quality collections.
//!
//! slskd stays logged in, shares and downloads all the time; this is where you search, pick
//! and download, over ssh or anywhere. Close it and everything keeps going.

mod api;
mod library;
mod rank;
mod shares;
mod ui;

use std::path::PathBuf;

const HELP: &str = "nekozame-seek: a TUI for Soulseek, meant for servers and high-quality collections

Usage:
  nekozame-seek                 Open
  nekozame-seek \"artist album\"  Open and search
  nekozame-seek organize        Import finished downloads with beets (for a timer)

Settings: ~/.config/nekozame-seek/config.toml

  On the server, next to slskd:
    url = \"http://localhost:5030\"            slskd's address
    api_key = \"...\"                          slskd API key, readwrite role
    downloads = \"/path/to/slskd/downloads\"   Downloads folder
    slskd_config = \"/path/to/slskd.yml\"      slskd's settings file
    slskd_paths = \"/music=/mnt/Music\"        slskd's paths = this machine's
    beets = \"beet\"                           beets command, \"\" for none

  On another computer:
    server = \"user@host\"                     Opens the server's nekozame-seek over ssh
";

/// with `server = "user@host"` in the settings, this computer only shows the server's own
/// nekozame-seek (over ssh): its settings, its downloads, its library. None when it isn't set
fn server() -> Option<String> {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
    let text = std::fs::read_to_string(home.join(".config/nekozame-seek/config.toml")).unwrap_or_default();
    let t: toml::Table = text.parse().unwrap_or_default();
    t.get("server").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
}

/// one word for the server's shell
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// the server's nekozame-seek, on this terminal; its exit code is ours
fn on_server(server: &str, args: &[String]) -> ! {
    // found where cargo and the release binary usually go, not only on the ssh PATH
    let mut remote = String::from("PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:$PATH\" COLORTERM=truecolor nekozame-seek");
    for a in args {
        remote.push(' ');
        remote.push_str(&quote(a));
    }
    let status = std::process::Command::new("ssh").arg("-t").arg("-q").arg(server).arg(remote).status();
    match status {
        Ok(s) => {
            let code = s.code().unwrap_or(1);
            if code == 255 {
                eprintln!("nekozame-seek: can't reach {server} over ssh");
            } else if code == 127 {
                eprintln!("nekozame-seek: nekozame-seek is not installed on {server}");
            }
            std::process::exit(code)
        }
        Err(e) => {
            eprintln!("nekozame-seek: ssh: {e}");
            std::process::exit(1)
        }
    }
}

pub struct Config {
    pub url: String,
    pub api_key: String,
    pub downloads: PathBuf,
    /// beets puts downloads away, when set: its command ("beet")
    pub beets: Option<String>,
    /// slskd's settings file, for the sharing tab, and its paths as this machine sees them
    pub slskd_config: Option<PathBuf>,
    pub slskd_paths: Option<String>,
}

fn config() -> Config {
    let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
    let text = std::fs::read_to_string(home.join(".config/nekozame-seek/config.toml")).unwrap_or_default();
    let t: toml::Table = text.parse().unwrap_or_default();
    let s = |k: &str, d: &str| t.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
    let mut api_key = s("api_key", "");
    if api_key.is_empty() {
        // on slskd's own machine, set up the nekozame way: its key, read where it's kept
        if let Ok(yml) = std::fs::read_to_string(home.join("slskd/app/slskd.yml")) {
            let re = regex::Regex::new(r"nekozame_seek:\s*\n\s*key:\s*(\S+)").unwrap();
            if let Some(c) = re.captures(&yml) {
                api_key = c[1].to_string();
            }
        }
    }
    Config {
        // beets: the command given, none when it's set to "", or beet when it's installed
        beets: match t.get("beets").and_then(|v| v.as_str()) {
            Some("") => None,
            Some(cmd) => Some(cmd.to_string()),
            None => installed("beet").then(|| "beet".to_string()),
        },
        slskd_config: Some(match s("slskd_config", "") {
            c if c.is_empty() => home.join("slskd/app/slskd.yml"),
            c => PathBuf::from(c.replacen('~', &home.display().to_string(), 1)),
        })
        .filter(|p| p.is_file()),
        slskd_paths: t.get("slskd_paths").and_then(|v| v.as_str()).map(str::to_string),
        url: s("url", "http://localhost:5030"),
        api_key,
        downloads: PathBuf::from(s("downloads", "")),
    }
}

/// whether a command is on the PATH
fn installed(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "-h" || a == "--help") {
        print!("{HELP}");
        return;
    }
    if let Some(server) = server() {
        on_server(&server, &args);
    }
    if args.first().is_some_and(|a| a == "organize") {
        let cfg = config();
        let api = api::Slskd::new(&cfg.url, &cfg.api_key);
        match library::organize(&cfg, &api) {
            Ok(lines) => lines.iter().for_each(|l| println!("{l}")),
            Err(e) => {
                eprintln!("nekozame-seek organize: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let first = if args.is_empty() { None } else { Some(args.join(" ")) };
    if let Err(e) = ui::run(config(), first) {
        eprintln!("nekozame-seek: {e}");
        std::process::exit(1);
    }
}
