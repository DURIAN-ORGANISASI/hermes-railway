use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

fn val(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_owned())
}

fn die(message: &str) -> ! {
    eprintln!("[hermes-railway] {message}");
    std::process::exit(1);
}

fn remove_existing(path: &Path) -> Result<(), String> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error.to_string()),
    };

    if metadata.file_type().is_symlink() || metadata.is_file() {
        fs::remove_file(path).map_err(|error| error.to_string())
    } else if metadata.is_dir() {
        fs::remove_dir_all(path).map_err(|error| error.to_string())
    } else {
        Err(format!("unsupported destination type at {}", path.display()))
    }
}

fn copy_dir(source: &Path, destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|error| error.to_string())?;

    for entry in fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let source_path = entry.path();
        let destination_path = destination.join(entry.file_name());
        let file_type = entry.file_type().map_err(|error| error.to_string())?;

        if file_type.is_dir() {
            copy_dir(&source_path, &destination_path)?;
        } else if file_type.is_symlink() {
            let target = fs::read_link(&source_path).map_err(|error| error.to_string())?;
            remove_existing(&destination_path)?;
            symlink(target, &destination_path).map_err(|error| error.to_string())?;
        } else if file_type.is_file() {
            fs::copy(&source_path, &destination_path).map_err(|error| error.to_string())?;
        } else {
            return Err(format!(
                "unsupported file type while relocating {}",
                source_path.display()
            ));
        }
    }

    let permissions = fs::metadata(source)
        .map_err(|error| error.to_string())?
        .permissions();
    fs::set_permissions(destination, permissions).map_err(|error| error.to_string())
}

fn relocate(source: &Path, destination: &Path) -> Result<(), String> {
    if let Some(parent) = source.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }

    match fs::symlink_metadata(source) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            let target = fs::read_link(source).map_err(|error| error.to_string())?;
            if target == destination {
                fs::create_dir_all(destination).map_err(|error| error.to_string())?;
                return Ok(());
            }
            return Err(format!(
                "{} points to unexpected path {}",
                source.display(),
                target.display()
            ));
        }
        Ok(metadata) if metadata.is_dir() => {
            fs::create_dir_all(destination).map_err(|error| error.to_string())?;
            copy_dir(source, destination)?;
            fs::remove_dir_all(source).map_err(|error| error.to_string())?;
        }
        Ok(_) => return Err(format!("{} is not a directory", source.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(destination).map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }

    symlink(destination, source).map_err(|error| error.to_string())
}

fn gateway(home: PathBuf) {
    let config = home.join("config.yaml");
    let lock = home.join(".gateway.lock");
    let mut waiting_for_setup = false;

    loop {
        if !config.is_file() {
            if !waiting_for_setup {
                eprintln!(
                    "[hermes-railway] Hermes config not found at {}; waiting for setup.",
                    config.display()
                );
                waiting_for_setup = true;
            }
            thread::sleep(Duration::from_secs(5));
            continue;
        }

        if waiting_for_setup {
            eprintln!("[hermes-railway] Hermes config found; starting the Gateway.");
            waiting_for_setup = false;
        }

        let result = Command::new("flock")
            .arg("-n")
            .arg(&lock)
            .arg("--")
            .args(["hermes", "gateway", "run"])
            .status();

        match result {
            Ok(status) if status.success() => {
                eprintln!("[hermes-railway] Gateway exited normally; retrying in 5 seconds.");
            }
            Ok(status) => {
                eprintln!(
                    "[hermes-railway] Gateway exited with {}; it will be retried in 5 seconds.",
                    status
                );
            }
            Err(error) => {
                eprintln!("[hermes-railway] Could not start Gateway: {error}");
            }
        }

        thread::sleep(Duration::from_secs(5));
    }
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(14_695_981_039_346_656_037_u64, |state, byte| {
        (state ^ u64::from(*byte)).wrapping_mul(1_099_511_628_211)
    })
}

const GATEWAY_PROCESS_PATTERN: &str = "hermes gateway run$";

fn restart_gateway() {
    match Command::new("pkill")
        .args(["-f", GATEWAY_PROCESS_PATTERN])
        .status()
    {
        Ok(status) if status.success() => {
            eprintln!("[hermes-railway] Stopped Gateway so it can reload config.yaml.");
        }
        Ok(_) => {
            eprintln!(
                "[hermes-railway] No matching Gateway process was found; the supervisor will use the new config on its next start."
            );
        }
        Err(error) => {
            eprintln!("[hermes-railway] Could not signal the Gateway: {error}");
        }
    }
}

fn watcher(home: PathBuf) {
    thread::spawn(move || {
        let config = home.join("config.yaml");
        let mut previous_hash = None;

        loop {
            if let Ok(contents) = fs::read(&config) {
                let current_hash = hash(&contents);
                if let Some(old_hash) = previous_hash {
                    if old_hash != current_hash {
                        restart_gateway();
                    }
                }
                previous_hash = Some(current_hash);
            }
            thread::sleep(Duration::from_secs(5));
        }
    });
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let first = chunk[0];
        let second = *chunk.get(1).unwrap_or(&0);
        let third = *chunk.get(2).unwrap_or(&0);

        output.push(TABLE[(first >> 2) as usize] as char);
        output.push(TABLE[(((first & 0b0000_0011) << 4) | (second >> 4)) as usize] as char);

        if chunk.len() > 1 {
            output.push(TABLE[(((second & 0b0000_1111) << 2) | (third >> 6)) as usize] as char);
        } else {
            output.push('=');
        }

        if chunk.len() > 2 {
            output.push(TABLE[(third & 0b0011_1111) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}

fn redact_ttyd_line(line: &str, encoded_credentials: &str, password: &str) -> String {
    let redacted = line.replace(encoded_credentials, "[redacted]");
    if password.is_empty() {
        redacted
    } else {
        redacted.replace(password, "[redacted]")
    }
}

fn forward_ttyd_stderr(
    stderr: std::process::ChildStderr,
    encoded_credentials: String,
    password: String,
) -> thread::JoinHandle<()> {
    thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut bytes = Vec::new();

        loop {
            bytes.clear();
            match reader.read_until(b'\n', &mut bytes) {
                Ok(0) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&bytes);
                    let safe_line = redact_ttyd_line(&line, &encoded_credentials, &password);
                    eprint!("{safe_line}");
                }
                Err(error) => {
                    eprintln!("[hermes-railway] Could not read ttyd log output: {error}");
                    break;
                }
            }
        }
    })
}

fn ubuntu() -> ! {
    let user = val("TERMINAL_USER", "");
    let password = val("TERMINAL_PASSWORD", "");

    if user.is_empty() {
        die("Set TERMINAL_USER in Railway Variables");
    }
    if user.contains(':') {
        die("TERMINAL_USER must not contain a colon");
    }
    if password.len() < 16 {
        die("TERMINAL_PASSWORD must be at least 16 characters");
    }

    let port = val("PORT", "8080");
    if port.parse::<u16>().is_err() {
        die("PORT must be a valid TCP port between 1 and 65535");
    }

    let home = PathBuf::from(val("HERMES_HOME", "/opt/data"));
    let runtime = PathBuf::from(val(
        "HERMES_RUNTIME_DIR",
        "/usr/local/share/hermes-tools",
    ));
    env::set_var("HERMES_HOME", &home);
    env::set_var("HERMES_RUNTIME_DIR", &runtime);
    env::set_var("UV_CACHE_DIR", val("UV_CACHE_DIR", "/tmp/uv-cache"));

    for (source, destination) in [
        (home.join("cache/partials"), runtime.join("cache/partials")),
        (home.join("tools"), runtime.join("tools")),
        (home.join("cache/uv"), runtime.join("cache/uv")),
        (home.join("installs"), runtime.join("installs")),
    ] {
        if let Err(error) = relocate(&source, &destination) {
            die(&format!("Storage relocation failed: {error}"));
        }
    }

    for path in [&home, Path::new("/data"), runtime.as_path()] {
        if let Err(error) = fs::create_dir_all(path) {
            die(&format!("Could not prepare {}: {error}", path.display()));
        }
    }

    if ["true", "1"].contains(&val("HERMES_AUTOSTART", "true").as_str()) {
        let gateway_home = home.clone();
        thread::spawn(move || gateway(gateway_home));
        watcher(home);
    } else {
        eprintln!(
            "[hermes-railway] Gateway auto-start is disabled; use start-hermes after setup."
        );
    }

    let credentials = format!("{user}:{password}");
    let encoded_credentials = encode_base64(credentials.as_bytes());
    eprintln!("[hermes-railway] Starting authenticated terminal on port {port}.");

    let mut child = match Command::new("/usr/local/bin/ttyd")
        .args([
            "--port",
            &port,
            "--credential",
            &credentials,
            "--writable",
            "--cwd",
            "/data",
            "bash",
            "--login",
        ])
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => die(&format!("Could not start ttyd: {error}")),
    };

    let stderr_forwarder = child.stderr.take().map(|stderr| {
        forward_ttyd_stderr(stderr, encoded_credentials, password)
    });

    let status = match child.wait() {
        Ok(status) => status,
        Err(error) => die(&format!("Could not wait for ttyd: {error}")),
    };

    if let Some(forwarder) = stderr_forwarder {
        let _ = forwarder.join();
    }

    die(&format!(
        "ttyd stopped unexpectedly with status {status}; Railway will restart the service."
    ));
}

fn start() -> ExitCode {
    let home = val("HERMES_HOME", "/opt/data");
    if let Err(error) = fs::create_dir_all(&home) {
        eprintln!("[hermes-railway] Could not create {home}: {error}");
        return ExitCode::FAILURE;
    }

    match Command::new("flock")
        .args([
            "-n",
            &format!("{home}/.gateway.lock"),
            "--",
            "hermes",
            "gateway",
            "run",
        ])
        .status()
    {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(error) => {
            eprintln!("[hermes-railway] Could not start Gateway: {error}");
            ExitCode::FAILURE
        }
    }
}

fn banner() {
    let os_release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let os_name = os_release
        .lines()
        .find(|line| line.starts_with("PRETTY_NAME="))
        .unwrap_or("PRETTY_NAME=Ubuntu")
        .trim_start_matches("PRETTY_NAME=")
        .trim_matches('"');

    println!(
        "{} | {} | {} | Hermes Agent",
        os_name,
        val("HOSTNAME", "railway"),
        val("TZ", "UTC")
    );
}

fn troubleshoot() -> ExitCode {
    let home = PathBuf::from(val("HERMES_HOME", "/opt/data"));
    let config = home.join("config.yaml");

    if !config.is_file() {
        println!(
            "Hermes config not found at {}. Complete hermes setup first.",
            config.display()
        );
        return ExitCode::SUCCESS;
    }

    println!("Config: found at {}", config.display());
    println!("Gateway status:");
    let _ = Command::new("hermes")
        .args(["gateway", "status"])
        .status();

    for (name, url) in [
        ("Telegram Bot API", "https://api.telegram.org"),
        ("Discord Gateway", "https://discord.com/api/v10/gateway"),
    ] {
        let result = Command::new("curl")
            .args([
                "-sS",
                "-o",
                "/dev/null",
                "-w",
                "%{http_code}",
                "--max-time",
                "10",
                url,
            ])
            .output();

        match result {
            Ok(output) => {
                let code = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                if code.is_empty() || code == "000" {
                    println!("{name}: network check failed");
                } else {
                    println!("{name}: reachable (HTTP {code})");
                }
            }
            Err(error) => println!("{name}: could not run curl ({error})"),
        }
    }

    println!(
        "For adapter/provider errors, inspect Hermes Gateway logs without sharing API keys or bot tokens."
    );
    ExitCode::SUCCESS
}

pub fn dispatch(args: &[String]) -> Option<ExitCode> {
    match args.first().map(String::as_str) {
        Some("ubuntu") => ubuntu(),
        Some("start") => Some(start()),
        Some("banner") => {
            banner();
            Some(ExitCode::SUCCESS)
        }
        Some("troubleshoot") => Some(troubleshoot()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        env::temp_dir().join(format!(
            "hermes-railway-{label}-{}-{nonce}",
            std::process::id()
        ))
    }

    #[test]
    fn gateway_process_pattern_matches_python_console_entrypoint() {
        assert_eq!(GATEWAY_PROCESS_PATTERN, "hermes gateway run$");
        assert!(!GATEWAY_PROCESS_PATTERN.starts_with('^'));
    }

    #[test]
    fn base64_credentials_match_basic_auth_encoding() {
        assert_eq!(encode_base64(b"user:pass"), "dXNlcjpwYXNz");
    }

    #[test]
    fn ttyd_log_redaction_removes_plain_and_encoded_passwords() {
        let encoded = encode_base64(b"operator:very-secret-password");
        let line = format!("credential: {encoded}; raw=very-secret-password");
        let safe = redact_ttyd_line(&line, &encoded, "very-secret-password");
        assert!(!safe.contains(&encoded));
        assert!(!safe.contains("very-secret-password"));
        assert!(safe.contains("[redacted]"));
    }

    #[test]
    fn directory_copy_preserves_symlinks() {
        let root = temp_dir("symlink-copy");
        let source = root.join("source");
        let destination = root.join("destination");
        fs::create_dir_all(&source).expect("create source");
        fs::write(source.join("target.txt"), "payload").expect("write target");
        symlink("target.txt", source.join("alias.txt")).expect("create source symlink");

        copy_dir(&source, &destination).expect("copy source directory");
        let copied_link = fs::symlink_metadata(destination.join("alias.txt"))
            .expect("read copied symlink metadata");
        assert!(copied_link.file_type().is_symlink());
        assert_eq!(
            fs::read_link(destination.join("alias.txt")).expect("read copied symlink"),
            PathBuf::from("target.txt")
        );
        assert_eq!(
            fs::read_to_string(destination.join("alias.txt")).expect("follow copied symlink"),
            "payload"
        );

        fs::remove_dir_all(root).expect("clean temporary directory");
    }
}
