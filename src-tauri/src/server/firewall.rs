//! Idempotent Windows Firewall rules for FileHop.
//!
//! Rules are created at first launch when the process can elevate enough to
//! change the firewall. Without administrator rights nothing crashes: the
//! returned status contains a clear message and ready-to-paste commands.

use std::path::Path;
use std::process::Output;

pub const TCP_RULE_NAME: &str = "FileHop TCP 7431";
pub const UDP_RULE_NAME: &str = "FileHop UDP 7433";
pub const TCP_PORT: u16 = 7431;
pub const UDP_PORT: u16 = 7433;
const FIREWALL_PROFILES: &str = "private,public";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirewallState {
    Ok,
    Missing,
    Partial,
    NeedsAdmin,
    Unknown,
}

impl FirewallState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Missing => "missing",
            Self::Partial => "partial",
            Self::NeedsAdmin => "needs_admin",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone)]
pub struct FirewallStatus {
    pub state: FirewallState,
    pub message: String,
    pub manual_command: Option<String>,
}

impl FirewallStatus {
    fn new(state: FirewallState, message: impl Into<String>) -> Self {
        Self {
            state,
            message: message.into(),
            manual_command: None,
        }
    }

    fn with_manual(mut self, program: &Path) -> Self {
        self.manual_command = Some(manual_commands(program));
        self
    }
}

#[derive(Debug, Clone, Copy)]
struct RuleSpec {
    name: &'static str,
    protocol: &'static str,
    port: u16,
}

const RULES: [RuleSpec; 2] = [
    RuleSpec {
        name: TCP_RULE_NAME,
        protocol: "TCP",
        port: TCP_PORT,
    },
    RuleSpec {
        name: UDP_RULE_NAME,
        protocol: "UDP",
        port: UDP_PORT,
    },
];

/// Command arguments for a new rule: inbound, allow, program-scoped, on the
/// two FileHop ports only, for both Private and Public profiles.
fn add_rule_args(spec: RuleSpec, program: &Path) -> Vec<String> {
    vec![
        "advfirewall".to_string(),
        "firewall".to_string(),
        "add".to_string(),
        "rule".to_string(),
        format!("name={}", spec.name),
        "dir=in".to_string(),
        "action=allow".to_string(),
        format!("program={}", program.display()),
        format!("protocol={}", spec.protocol),
        format!("localport={}", spec.port),
        format!("profile={FIREWALL_PROFILES}"),
        "enable=yes".to_string(),
    ]
}

/// `netsh ... set rule` keeps the rule name stable and updates the program
/// path, protocol, port, profile and enabled state in place.
fn set_rule_args(spec: RuleSpec, program: &Path) -> Vec<String> {
    vec![
        "advfirewall".to_string(),
        "firewall".to_string(),
        "set".to_string(),
        "rule".to_string(),
        format!("name={}", spec.name),
        "new".to_string(),
        "dir=in".to_string(),
        "action=allow".to_string(),
        format!("program={}", program.display()),
        format!("protocol={}", spec.protocol),
        format!("localport={}", spec.port),
        format!("profile={FIREWALL_PROFILES}"),
        "enable=yes".to_string(),
    ]
}

pub fn manual_commands(program: &Path) -> String {
    RULES
        .iter()
        .map(|spec| {
            let program = program.display();
            if rule_exists(spec.name).unwrap_or(false) {
                format!(
                    "netsh advfirewall firewall set rule name=\"{}\" new dir=in action=allow program=\"{program}\" protocol={} localport={} profile={FIREWALL_PROFILES} enable=yes",
                    spec.name, spec.protocol, spec.port
                )
            } else {
                format!(
                    "netsh advfirewall firewall add rule name=\"{}\" dir=in action=allow program=\"{program}\" protocol={} localport={} profile={FIREWALL_PROFILES} enable=yes",
                    spec.name, spec.protocol, spec.port
                )
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Read-only check. It is safe without administrator rights and is used by
/// the UI refresh command.
pub fn inspect_rules() -> FirewallStatus {
    let tcp = rule_exists(TCP_RULE_NAME);
    let udp = rule_exists(UDP_RULE_NAME);
    let status = match (tcp, udp) {
        (Some(true), Some(true)) => FirewallStatus::new(
            FirewallState::Ok,
            "Входящие правила брандмауэра для TCP 7431 и UDP 7433 найдены.",
        ),
        (Some(false), Some(false)) => FirewallStatus::new(
            FirewallState::Missing,
            "Входящие правила брандмауэра не найдены. Windows может блокировать discovery и подключения.",
        ),
        (Some(true), Some(false)) | (Some(false), Some(true)) => FirewallStatus::new(
            FirewallState::Partial,
            "Найдено только одно из двух входящих правил FileHop.",
        ),
        _ => FirewallStatus::new(
            FirewallState::Unknown,
            "Не удалось прочитать состояние правил брандмауэра.",
        ),
    };
    if matches!(
        status.state,
        FirewallState::Missing | FirewallState::Partial
    ) && let Ok(program) = std::env::current_exe()
    {
        return status.with_manual(&program);
    }
    status
}

/// Create or update both stable rules. Never panics: every failure becomes a
/// status that the UI can display.
pub fn ensure_rules(program: &Path) -> FirewallStatus {
    if program.as_os_str().is_empty() {
        return FirewallStatus::new(
            FirewallState::Unknown,
            "Не удалось определить путь к исполняемому файлу FileHop.",
        );
    }

    let mut failures = Vec::new();
    for spec in RULES {
        let exists = rule_exists(spec.name).unwrap_or(false);
        let args = if exists {
            set_rule_args(spec, program)
        } else {
            add_rule_args(spec, program)
        };
        match run_netsh(&args) {
            Ok(output) if output.status.success() => {}
            Ok(output) => failures.push(format!("{}: {}", spec.name, output_excerpt(&output))),
            Err(error) => failures.push(format!("{}: {}", spec.name, error)),
        }
    }

    if failures.is_empty() {
        return inspect_rules();
    }

    FirewallStatus::new(
        FirewallState::NeedsAdmin,
        format!(
            "Не удалось создать правила брандмауэра. Скорее всего, нужны права администратора. Запустите FileHop от имени администратора или выполните команды ниже в окне с повышенными правами. Подробности: {}",
            failures.join("; ")
        ),
    )
    .with_manual(program)
}

/// `netsh` writes in the console OEM code page, not UTF-8. Decoding it as
/// UTF-8 turns Russian error text into question marks, which used to leak into
/// the UI. ASCII and valid UTF-8 are passed through untouched.
#[cfg(windows)]
fn decode_console(bytes: &[u8]) -> String {
    if bytes.is_empty() || bytes.is_ascii() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};
    let len = bytes.len() as i32;
    let required =
        unsafe { MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), len, std::ptr::null_mut(), 0) };
    if required <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wide = vec![0u16; required as usize];
    let written = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            len,
            wide.as_mut_ptr(),
            required,
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    String::from_utf16_lossy(&wide[..written as usize])
}

#[cfg(not(windows))]
fn decode_console(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn output_excerpt(output: &Output) -> String {
    let mut text = decode_console(&output.stdout).trim().to_string();
    let stderr = decode_console(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&stderr);
    }
    if text.is_empty() {
        text = format!("код выхода {}", output.status);
    }
    text.chars().take(300).collect()
}

fn rule_exists(name: &str) -> Option<bool> {
    let args = vec![
        "advfirewall".to_string(),
        "firewall".to_string(),
        "show".to_string(),
        "rule".to_string(),
        format!("name={name}"),
    ];
    run_netsh(&args).ok().map(|output| output.status.success())
}

#[cfg(windows)]
fn run_netsh(args: &[String]) -> std::io::Result<Output> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("netsh")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

#[cfg(not(windows))]
fn run_netsh(_args: &[String]) -> std::io::Result<Output> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "брандмауэр Windows доступен только на Windows",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_rule_is_inbound_program_scoped_and_limited_to_one_port() {
        let program = Path::new(r"C:\Program Files\FileHop\filehop-temp.exe");
        let args = add_rule_args(RULES[0], program).join(" ");
        assert!(args.contains("name=FileHop TCP 7431"));
        assert!(args.contains("dir=in"));
        assert!(args.contains("action=allow"));
        assert!(args.contains("program=C:\\Program Files\\FileHop\\filehop-temp.exe"));
        assert!(args.contains("protocol=TCP"));
        assert!(args.contains("localport=7431"));
        assert!(args.contains("profile=private,public"));
        assert!(args.contains("enable=yes"));
        assert!(!args.contains("7432"));
        assert!(!args.contains("7433"));
    }

    #[test]
    fn udp_rule_uses_only_udp_7433() {
        let program = Path::new(r"C:\FileHop\filehop-temp.exe");
        let args = add_rule_args(RULES[1], program).join(" ");
        assert!(args.contains("name=FileHop UDP 7433"));
        assert!(args.contains("protocol=UDP"));
        assert!(args.contains("localport=7433"));
        assert!(!args.contains("7431"));
    }

    #[test]
    fn set_rule_keeps_stable_name_and_scope() {
        let program = Path::new(r"C:\FileHop\filehop-temp.exe");
        let args = set_rule_args(RULES[0], program).join(" ");
        assert!(args.contains("set rule"));
        assert!(args.contains("name=FileHop TCP 7431"));
        assert!(args.contains("new"));
        assert!(args.contains("dir=in"));
        assert!(args.contains("action=allow"));
        assert!(args.contains("program=C:\\FileHop\\filehop-temp.exe"));
        assert!(args.contains("protocol=TCP"));
        assert!(args.contains("localport=7431"));
        assert!(args.contains("profile=private,public"));
        assert!(args.contains("enable=yes"));
    }

    #[cfg(windows)]
    #[test]
    fn netsh_oem_output_is_decoded_without_question_marks() {
        let oem = [0x8E, 0xE2, 0xAA, 0xA0, 0xA7, 0xA0, 0xAD, 0xAE];
        assert_eq!(decode_console(&oem), "Отказано");
        assert!(!decode_console(&oem).contains('\u{FFFD}'));
        assert_eq!(decode_console(b"Access is denied."), "Access is denied.");
    }

    #[test]
    fn firewall_state_strings_are_stable_for_the_ui() {
        assert_eq!(FirewallState::Ok.as_str(), "ok");
        assert_eq!(FirewallState::Missing.as_str(), "missing");
        assert_eq!(FirewallState::Partial.as_str(), "partial");
        assert_eq!(FirewallState::NeedsAdmin.as_str(), "needs_admin");
        assert_eq!(FirewallState::Unknown.as_str(), "unknown");
    }
}
