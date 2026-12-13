use qrcode::render::unicode::Dense1x2;
use qrcode::QrCode;
use std::env;
use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::process::{Command, ExitCode};

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Colors {
    blue: &'static str,
    green: &'static str,
    yellow: &'static str,
    red: &'static str,
    bold: &'static str,
    dim: &'static str,
    reset: &'static str,
}

impl Colors {
    fn new(enabled: bool) -> Self {
        if enabled {
            Self {
                blue: "\x1b[34m",
                green: "\x1b[32m",
                yellow: "\x1b[33m",
                red: "\x1b[31m",
                bold: "\x1b[1m",
                dim: "\x1b[2m",
                reset: "\x1b[0m",
            }
        } else {
            Self {
                blue: "",
                green: "",
                yellow: "",
                red: "",
                bold: "",
                dim: "",
                reset: "",
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum CommandMode {
    Interactive,
    List,
    Active,
    Target(String),
    Help,
    Version,
}

#[derive(Debug, PartialEq, Eq)]
struct CliConfig {
    mode: CommandMode,
    show_password: bool,
    no_color: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WifiConnection {
    name: String,
    active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SecurityType {
    Wpa(String),
    Wep(String),
    NoPass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WifiDetails {
    profile_name: String,
    ssid: String,
    security: SecurityType,
    hidden: bool,
}

fn binary_name() -> String {
    env::args()
        .next()
        .and_then(|arg0| {
            Path::new(&arg0)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_NAME").to_string())
}

fn parse_args<I, S>(args: I) -> Result<CliConfig, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut mode: Option<CommandMode> = None;
    let mut show_password = false;
    let mut no_color = false;
    let mut after_double_dash = false;

    for raw_arg in args.into_iter().skip(1) {
        let arg: String = raw_arg.into();

        if !after_double_dash && arg == "--" {
            after_double_dash = true;
            continue;
        }

        if !after_double_dash && arg.starts_with('-') && arg != "-" {
            match arg.as_str() {
                "-h" | "--help" => {
                    return Ok(CliConfig {
                        mode: CommandMode::Help,
                        show_password,
                        no_color,
                    });
                }
                "-v" | "--version" => {
                    return Ok(CliConfig {
                        mode: CommandMode::Version,
                        show_password,
                        no_color,
                    });
                }
                "-l" | "--list" => {
                    if mode.is_some() {
                        return Err(
                            "Conflicting options provided. Run with `--help` for usage."
                                .to_string(),
                        );
                    }
                    mode = Some(CommandMode::List);
                }
                "-a" | "--active" => {
                    if mode.is_some() {
                        return Err(
                            "Conflicting options provided. Run with `--help` for usage."
                                .to_string(),
                        );
                    }
                    mode = Some(CommandMode::Active);
                }
                "-p" | "--show-password" => {
                    show_password = true;
                }
                "--no-color" => {
                    no_color = true;
                }
                _ => {
                    return Err(format!(
                        "Unknown option `{}`. Run with `--help` for usage.",
                        arg
                    ));
                }
            }
        } else {
            if mode.is_some() {
                return Err(
                    "Too many arguments provided. Expected at most one network name or SSID."
                        .to_string(),
                );
            }
            mode = Some(CommandMode::Target(arg));
        }
    }

    Ok(CliConfig {
        mode: mode.unwrap_or(CommandMode::Interactive),
        show_password,
        no_color,
    })
}

fn print_help(bin: &str, c: &Colors) {
    println!(
        "{}{} {} — Generate Wi-Fi QR codes in your terminal{}\n",
        c.bold, bin, VERSION, c.reset
    );
    println!("{}USAGE:{}", c.blue, c.reset);
    println!("  {} [OPTIONS] [SSID | CONNECTION_NAME]\n", bin);
    println!("{}MODES:{}", c.blue, c.reset);
    println!("  (no args)              Interactively pick a saved Wi-Fi network");
    println!("  <SSID>                 Generate QR code directly for a saved Wi-Fi network");
    println!("  -a, --active           Generate QR code for the currently active Wi-Fi");
    println!("  -l, --list             List all saved Wi-Fi connection profiles\n");
    println!("{}OPTIONS:{}", c.blue, c.reset);
    println!("  -p, --show-password    Display network credentials in plain text below QR");
    println!("      --no-color         Disable colored terminal output");
    println!("  -h, --help             Print this help message");
    println!("  -v, --version          Print version information\n");
    println!("{}EXAMPLES:{}", c.blue, c.reset);
    println!("  {}", bin);
    println!("  {} --active", bin);
    println!("  {} \"HomeWiFi\" --show-password", bin);
    println!("  {} --list", bin);
}

fn is_nmcli_available() -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path_var).any(|dir| dir.join("nmcli").is_file())
}

fn unescape_nmcli_terse(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            } else {
                out.push('\\');
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn split_nmcli_terse_last_two(line: &str) -> Option<(String, &str, &str)> {
    let (rest, active) = line.rsplit_once(':')?;
    let (raw_name, conn_type) = rest.rsplit_once(':')?;
    Some((unescape_nmcli_terse(raw_name), conn_type, active))
}

fn parse_nmcli_connections(raw_output: &str) -> Vec<WifiConnection> {
    let mut connections: Vec<WifiConnection> = Vec::new();

    for line in raw_output.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            continue;
        }
        let Some((name, conn_type, active)) = split_nmcli_terse_last_two(trimmed) else {
            continue;
        };
        if name.is_empty() || conn_type != "802-11-wireless" {
            continue;
        }
        let is_active = active == "yes";
        if let Some(existing) = connections.iter_mut().find(|c| c.name == name) {
            if is_active {
                existing.active = true;
            }
        } else {
            connections.push(WifiConnection {
                name,
                active: is_active,
            });
        }
    }

    connections
}

fn list_wifi_connections() -> Result<Vec<WifiConnection>, String> {
    let output = Command::new("nmcli")
        .args(["-t", "-f", "NAME,TYPE,ACTIVE", "connection", "show"])
        .output()
        .map_err(|err| format!("Failed to execute `nmcli`: {}", err))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "NetworkManager (`nmcli`) returned an error while listing connections.".to_string()
        } else {
            format!("`nmcli` error: {}", stderr)
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_nmcli_connections(&stdout))
}

fn parse_wifi_details(profile_name: &str, raw_output: &str) -> Result<WifiDetails, String> {
    let mut ssid = String::new();
    let mut hidden = false;
    let mut key_mgmt = String::new();
    let mut psk = String::new();
    let mut wep_key0 = String::new();

    for line in raw_output.lines() {
        let trimmed = line.trim_end_matches('\r');
        let Some((key, raw_val)) = trimmed.split_once(':') else {
            continue;
        };
        let val = unescape_nmcli_terse(raw_val);
        match key.trim() {
            "802-11-wireless.ssid" => ssid = val,
            "802-11-wireless.hidden" => {
                hidden = matches!(val.trim().to_ascii_lowercase().as_str(), "yes" | "true" | "1");
            }
            "802-11-wireless-security.key-mgmt" => {
                key_mgmt = val.trim().to_ascii_lowercase();
            }
            "802-11-wireless-security.psk" => psk = val,
            "802-11-wireless-security.wep-key0" => wep_key0 = val,
            _ => {}
        }
    }

    if ssid.is_empty() {
        ssid = profile_name.to_string();
    }

    let security = match key_mgmt.as_str() {
        "wpa-eap" | "ieee8021x" | "wpa-eap-suite-b-192" => {
            return Err(format!(
                "Network `{}` uses Enterprise (802.1X/EAP) authentication, which is not supported by standard Wi-Fi QR codes.",
                ssid
            ));
        }
        "" | "none" => {
            if wep_key0 == "<hidden>" {
                return Err(format!(
                    "Permission denied reading WEP key for `{}`. Try running with `sudo`.",
                    ssid
                ));
            } else if !wep_key0.is_empty() {
                SecurityType::Wep(wep_key0)
            } else {
                SecurityType::NoPass
            }
        }
        "owe" => SecurityType::NoPass,
        "wpa-psk" | "sae" | "wpa-psk-sha256" => {
            if !psk.is_empty() && psk != "<hidden>" {
                SecurityType::Wpa(psk)
            } else {
                return Err(format!(
                    "Could not retrieve the password for `{}`. You may need elevated privileges—try running with `sudo`.",
                    ssid
                ));
            }
        }
        _ => {
            if !psk.is_empty() && psk != "<hidden>" {
                SecurityType::Wpa(psk)
            } else if !wep_key0.is_empty() && wep_key0 != "<hidden>" {
                SecurityType::Wep(wep_key0)
            } else {
                return Err(format!(
                    "Could not retrieve credentials for `{}` (key-mgmt: `{}`). Try running with `sudo`.",
                    ssid, key_mgmt
                ));
            }
        }
    };

    Ok(WifiDetails {
        profile_name: profile_name.to_string(),
        ssid,
        security,
        hidden,
    })
}

fn fetch_wifi_details(profile_name: &str) -> Result<WifiDetails, String> {
    let output = Command::new("nmcli")
        .args([
            "-s",
            "-t",
            "-f",
            "802-11-wireless.ssid,802-11-wireless.hidden,802-11-wireless-security.key-mgmt,802-11-wireless-security.psk,802-11-wireless-security.wep-key0",
            "connection",
            "show",
            profile_name,
        ])
        .output()
        .map_err(|err| format!("Failed to execute `nmcli`: {}", err))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("Failed to inspect Wi-Fi profile `{}`.", profile_name)
        } else {
            format!("`nmcli` error for `{}`: {}", profile_name, stderr)
        });
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_wifi_details(profile_name, &stdout)
}

fn resolve_target_connection(
    target: &str,
    connections: &[WifiConnection],
) -> Result<WifiDetails, String> {
    if let Some(exact) = connections.iter().find(|c| c.name == target) {
        return fetch_wifi_details(&exact.name);
    }

    for conn in connections {
        if let Ok(details) = fetch_wifi_details(&conn.name) {
            if details.ssid == target {
                return Ok(details);
            }
        }
    }

    Err(format!(
        "No saved Wi-Fi network matching `{}` was found. Use `--list` to view saved networks.",
        target
    ))
}

fn escape_wifi_field(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' | ';' | ',' | '"' | ':' => {
                escaped.push('\\');
                escaped.push(ch);
            }
            _ => escaped.push(ch),
        }
    }
    escaped
}

fn build_wifi_payload(details: &WifiDetails) -> String {
    let escaped_ssid = escape_wifi_field(&details.ssid);
    let hidden_segment = if details.hidden { "H:true;" } else { "" };

    match &details.security {
        SecurityType::Wpa(password) => {
            let escaped_pw = escape_wifi_field(password);
            format!(
                "WIFI:T:WPA;S:{};P:{};{};",
                escaped_ssid, escaped_pw, hidden_segment
            )
        }
        SecurityType::Wep(password) => {
            let escaped_pw = escape_wifi_field(password);
            format!(
                "WIFI:T:WEP;S:{};P:{};{};",
                escaped_ssid, escaped_pw, hidden_segment
            )
        }
        SecurityType::NoPass => {
            format!("WIFI:T:nopass;S:{};{};", escaped_ssid, hidden_segment)
        }
    }
}

fn render_qr_code(payload: &str) -> Result<String, String> {
    let code = QrCode::new(payload.as_bytes())
        .map_err(|err| format!("Failed to encode Wi-Fi data into a QR code: {}", err))?;

    Ok(code
        .render::<Dense1x2>()
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .build())
}

fn print_qr_output(details: &WifiDetails, show_password: bool, c: &Colors) -> Result<(), String> {
    let payload = build_wifi_payload(details);
    let qr_art = render_qr_code(&payload)?;

    println!();
    if details.profile_name != details.ssid {
        println!(
            "{}Network:{} {}{}{} {}({}){}",
            c.blue, c.reset, c.bold, details.ssid, c.reset, c.dim, details.profile_name, c.reset
        );
    } else {
        println!(
            "{}Network:{} {}{}{}",
            c.blue, c.reset, c.bold, details.ssid, c.reset
        );
    }

    if details.hidden {
        println!("{}Visibility:{} {}Hidden SSID{}", c.blue, c.reset, c.yellow, c.reset);
    }

    println!("{}\n{}{}", c.green, qr_art, c.reset);

    if show_password {
        match &details.security {
            SecurityType::Wpa(pw) => {
                println!("{}Security:{} WPA/WPA2/WPA3", c.blue, c.reset);
                println!("{}Password:{} {}", c.blue, c.reset, pw);
            }
            SecurityType::Wep(pw) => {
                println!("{}Security:{} WEP", c.blue, c.reset);
                println!("{}Password:{} {}", c.blue, c.reset, pw);
            }
            SecurityType::NoPass => {
                println!("{}Security:{} Open (no password)", c.blue, c.reset);
            }
        }
    }

    Ok(())
}

fn select_wifi(connections: &[WifiConnection], c: &Colors) -> Result<Option<WifiConnection>, String> {
    println!("{}Available Saved Wi-Fi Networks:{}\n", c.blue, c.reset);

    for (i, conn) in connections.iter().enumerate() {
        if conn.active {
            println!(
                "  {}{}. {}{} {}[active]{}",
                c.green,
                i + 1,
                conn.name,
                c.reset,
                c.yellow,
                c.reset
            );
        } else {
            println!("  {}{}. {}{}", c.green, i + 1, conn.name, c.reset);
        }
    }

    print!(
        "\nEnter network number (1-{}) or `q` to quit: ",
        connections.len()
    );
    io::stdout()
        .flush()
        .map_err(|err| format!("Failed to flush stdout: {}", err))?;

    let mut input = String::new();
    let bytes_read = io::stdin()
        .read_line(&mut input)
        .map_err(|err| format!("Failed to read user input: {}", err))?;

    if bytes_read == 0 {
        println!();
        return Ok(None);
    }

    let trimmed = input.trim();
    if trimmed.eq_ignore_ascii_case("q") || trimmed.eq_ignore_ascii_case("quit") {
        return Ok(None);
    }

    match trimmed.parse::<usize>() {
        Ok(num) if num >= 1 && num <= connections.len() => Ok(Some(connections[num - 1].clone())),
        _ => Err(format!(
            "Invalid selection `{}`. Please enter a number between 1 and {}.",
            trimmed,
            connections.len()
        )),
    }
}

fn run() -> Result<(), (String, u8)> {
    let bin = binary_name();
    let config = parse_args(env::args()).map_err(|msg| (msg, 2))?;

    let no_color_env = env::var_os("NO_COLOR").is_some();
    let stdout_is_tty = io::stdout().is_terminal();
    let colors_enabled = !config.no_color && !no_color_env && stdout_is_tty;
    let c = Colors::new(colors_enabled);

    match config.mode {
        CommandMode::Help => {
            print_help(&bin, &c);
            return Ok(());
        }
        CommandMode::Version => {
            println!("{} {}", bin, VERSION);
            return Ok(());
        }
        _ => {}
    }

    if !is_nmcli_available() {
        return Err((
            "`nmcli` was not found in PATH. Ensure NetworkManager is installed.".to_string(),
            1,
        ));
    }

    let connections = list_wifi_connections().map_err(|msg| (msg, 1))?;

    match config.mode {
        CommandMode::List => {
            if connections.is_empty() {
                return Err(("No saved Wi-Fi connections found.".to_string(), 1));
            }
            for conn in &connections {
                if colors_enabled && conn.active {
                    println!("{} {}[active]{}", conn.name, c.yellow, c.reset);
                } else {
                    println!("{}", conn.name);
                }
            }
            Ok(())
        }
        CommandMode::Active => {
            let active_conn = connections.iter().find(|conn| conn.active).ok_or_else(|| {
                (
                    "No active Wi-Fi connection found. Connect to a network or select one interactively."
                        .to_string(),
                    1,
                )
            })?;
            let details = fetch_wifi_details(&active_conn.name).map_err(|msg| (msg, 1))?;
            print_qr_output(&details, config.show_password, &c).map_err(|msg| (msg, 1))
        }
        CommandMode::Target(target) => {
            let details =
                resolve_target_connection(&target, &connections).map_err(|msg| (msg, 1))?;
            print_qr_output(&details, config.show_password, &c).map_err(|msg| (msg, 1))
        }
        CommandMode::Interactive => {
            if connections.is_empty() {
                return Err(("No saved Wi-Fi connections found.".to_string(), 1));
            }
            let Some(selected) = select_wifi(&connections, &c).map_err(|msg| (msg, 1))? else {
                return Ok(());
            };
            let details = fetch_wifi_details(&selected.name).map_err(|msg| (msg, 1))?;
            print_qr_output(&details, config.show_password, &c).map_err(|msg| (msg, 1))
        }
        CommandMode::Help | CommandMode::Version => Ok(()),
    }
}

fn main() -> ExitCode {
    let no_color_env = env::var_os("NO_COLOR").is_some();
    let stderr_is_tty = io::stderr().is_terminal();
    let c = Colors::new(!no_color_env && stderr_is_tty);

    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((message, code)) => {
            eprintln!("{}Error:{} {}", c.red, c.reset, message);
            ExitCode::from(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escape_wifi_field() {
        assert_eq!(escape_wifi_field("SimpleNet"), "SimpleNet");
        assert_eq!(
            escape_wifi_field(r#"P@ss;w:o,r"d\1"#),
            r#"P@ss\;w\:o\,r\"d\\1"#
        );
    }

    #[test]
    fn test_build_wifi_payload_variants() {
        let wpa = WifiDetails {
            profile_name: "Home".into(),
            ssid: "Home:Net".into(),
            security: SecurityType::Wpa("s;ecret".into()),
            hidden: false,
        };
        assert_eq!(
            build_wifi_payload(&wpa),
            r"WIFI:T:WPA;S:Home\:Net;P:s\;ecret;;"
        );

        let hidden_wep = WifiDetails {
            profile_name: "Legacy".into(),
            ssid: "HiddenNet".into(),
            security: SecurityType::Wep("abcde".into()),
            hidden: true,
        };
        assert_eq!(
            build_wifi_payload(&hidden_wep),
            "WIFI:T:WEP;S:HiddenNet;P:abcde;H:true;;"
        );

        let open = WifiDetails {
            profile_name: "Cafe".into(),
            ssid: "Free WiFi".into(),
            security: SecurityType::NoPass,
            hidden: false,
        };
        assert_eq!(build_wifi_payload(&open), "WIFI:T:nopass;S:Free WiFi;;");
    }

    #[test]
    fn test_parse_nmcli_connections() {
        let sample = "\
Wired connection 1:802-3-ethernet:yes
lo:loopback:yes
Home_Floor2:802-11-wireless:yes
MY_NAME_WIFI:802-11-wireless:no
Cafe\\:5G:802-11-wireless:no
wg0:wireguard:yes
";
        let conns = parse_nmcli_connections(sample);
        assert_eq!(
            conns,
            vec![
                WifiConnection {
                    name: "Home_Floor2".into(),
                    active: true,
                },
                WifiConnection {
                    name: "MY_NAME_WIFI".into(),
                    active: false,
                },
                WifiConnection {
                    name: "Cafe:5G".into(),
                    active: false,
                },
            ]
        );
    }

    #[test]
    fn test_parse_wifi_details() {
        let raw_wpa = "\
802-11-wireless.ssid:MySSID
802-11-wireless.hidden:yes
802-11-wireless-security.key-mgmt:wpa-psk
802-11-wireless-security.psk:pass\\:123
802-11-wireless-security.wep-key0:
";
        let details = parse_wifi_details("Auto MySSID", raw_wpa).unwrap();
        assert_eq!(details.ssid, "MySSID");
        assert!(details.hidden);
        assert_eq!(details.security, SecurityType::Wpa("pass:123".into()));

        let raw_open = "\
802-11-wireless.ssid:AirportFree
802-11-wireless.hidden:no
802-11-wireless-security.key-mgmt:
802-11-wireless-security.psk:
802-11-wireless-security.wep-key0:
";
        let open_details = parse_wifi_details("AirportFree", raw_open).unwrap();
        assert_eq!(open_details.security, SecurityType::NoPass);
    }

    #[test]
    fn test_parse_args() {
        let cfg = parse_args(["wifiqrgen", "-p", "HomeWiFi"]).unwrap();
        assert_eq!(
            cfg,
            CliConfig {
                mode: CommandMode::Target("HomeWiFi".into()),
                show_password: true,
                no_color: false,
            }
        );

        let dash_ssid = parse_args(["wifiqrgen", "--", "-DashNet-"]).unwrap();
        assert_eq!(dash_ssid.mode, CommandMode::Target("-DashNet-".into()));

        assert!(parse_args(["wifiqrgen", "--unknown"]).is_err());
        assert!(parse_args(["wifiqrgen", "--list", "--active"]).is_err());
    }

    #[test]
    fn test_render_qr_code() {
        let rendered = render_qr_code("WIFI:T:WPA;S:Test;P:12345678;;").unwrap();
        assert!(!rendered.trim().is_empty());
    }
}
