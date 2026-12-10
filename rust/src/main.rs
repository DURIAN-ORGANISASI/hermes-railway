use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
mod ubuntu;

const HOME: &str = "/opt/data";
// Call the official dispatcher rather than /init directly. It selects the
// supervised PID-1 path or the supported non-PID-1 fallback, including the
// upstream stage2 bootstrap in both cases.
const UPSTREAM_DISPATCH: &str = "/opt/hermes/docker/entrypoint-dispatch.sh";

fn value(key: &str) -> String {
    env::var(key).unwrap_or_default()
}

fn has_value(input: &str) -> bool {
    !input.trim().is_empty()
}

fn fail(message: impl AsRef<str>) -> ! {
    eprintln!("[hermes-railway] {}", message.as_ref());
    std::process::exit(1);
}

fn validate_dashboard() {
    let username = value("USERNAME");
    let password = value("PASSWORD");
    let secret = value("SECRET");

    if username.is_empty() {
        fail("Set USERNAME in Railway Variables");
    }
    if password.is_empty() {
        fail("Set PASSWORD in Railway Variables");
    }
    if secret.is_empty() {
        fail("Set SECRET in Railway Variables");
    }
    if secret.chars().count() < 32 {
        fail("SECRET must be at least 32 characters. Generate one with: openssl rand -base64 32");
    }
    if [&username, &password, &secret]
        .iter()
        .any(|item| item.contains('\n') || item.contains('\r'))
    {
        fail("Dashboard credentials must not contain newline characters.");
    }

    env::set_var("HERMES_HOME", HOME);
    env::set_var("HERMES_DASHBOARD", "1");
    env::set_var("HERMES_DASHBOARD_HOST", "0.0.0.0");
    env::set_var("HERMES_DASHBOARD_BASIC_AUTH_USERNAME", username);
    env::set_var("HERMES_DASHBOARD_BASIC_AUTH_PASSWORD", password);
    env::set_var("HERMES_DASHBOARD_BASIC_AUTH_SECRET", secret);
    env::set_var("HERMES_DASHBOARD_PORT", {
        let port = value("PORT");
        if port.is_empty() { "9119".to_owned() } else { port }
    });
}

#[derive(Clone)]
struct Provider {
    name: &'static str,
    key: &'static str,
    model_key: &'static str,
    default_model: &'static str,
}

fn providers() -> [Provider; 4] {
    [
        Provider {
            name: "custom:groq",
            key: "GROQ_API_KEY",
            model_key: "GROQ_MODEL",
            default_model: "openai/gpt-oss-20b",
        },
        Provider {
            name: "custom:mistral",
            key: "MISTRAL_API_KEY",
            model_key: "MISTRAL_MODEL",
            default_model: "ministral-3b-latest",
        },
        Provider {
            name: "nvidia",
            key: "NVIDIA_API_KEY",
            model_key: "NVIDIA_MODEL",
            default_model: "nvidia/nemotron-3.5-super-vl-120b-a12b",
        },
        Provider {
            name: "gemini",
            key: "GEMINI_API_KEY",
            model_key: "GEMINI_MODEL",
            default_model: "gemini-4-hydrogen",
        },
    ]
}

fn is_valid_model_id(model: &str) -> bool {
    !model.is_empty()
        && model
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:/-".contains(&b))
}

fn validate_model(provider: &str, model: &str) {
    if !is_valid_model_id(model) {
        fail(format!(
            "Invalid model ID for {provider}. Use only letters, digits, dot, underscore, colon, slash, and hyphen."
        ));
    }
}

fn write_config(home: &PathBuf, content: &str) -> std::io::Result<()> {
    fs::create_dir_all(home)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temp = home.join(format!(".config.yaml.{}.{}", std::process::id(), nonce));
    let final_path = home.join("config.yaml");

    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temp, &final_path)?;
        Ok::<(), std::io::Error>(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn generate_config() {
    if !has_value(&value("GEMINI_API_KEY")) && has_value(&value("GOOGLE_API_KEY")) {
        env::set_var("GEMINI_API_KEY", value("GOOGLE_API_KEY"));
    }
    let home = PathBuf::from({
        let configured = value("HERMES_HOME");
        if configured.is_empty() { HOME.to_owned() } else { configured }
    });

    let mut active: Vec<(&'static str, String)> = Vec::new();
    for provider in providers() {
        let key = value(provider.key);
        if has_value(&key) {
            let override_model = value(provider.model_key);
            let model = if has_value(&override_model) {
                override_model.trim().to_owned()
            } else {
                provider.default_model.to_owned()
            };
            validate_model(provider.name, &model);
            active.push((provider.name, model));
        }
    }

    if active.is_empty() {
        fail("No provider API key found. Set at least one non-empty key: GROQ_API_KEY, MISTRAL_API_KEY, NVIDIA_API_KEY, GEMINI_API_KEY, or GOOGLE_API_KEY.");
    }

    let (primary_provider, primary_model) = &active[0];
    let mut config = format!(
        "model:\n  provider: \"{primary_provider}\"\n  default: \"{primary_model}\"\n"
    );

    let groq_active = active.iter().any(|(name, _)| *name == "custom:groq");
    let mistral_active = active.iter().any(|(name, _)| *name == "custom:mistral");
    if groq_active || mistral_active {
        config.push_str("\nproviders:\n");
        if groq_active {
            config.push_str(
                "  groq:\n    api: https://api.groq.com/openai/v1\n    key_env: GROQ_API_KEY\n",
            );
        }
        if mistral_active {
            config.push_str(
                "  mistral:\n    api: https://api.mistral.ai/v1\n    key_env: MISTRAL_API_KEY\n",
            );
        }
    }

    if active.len() > 1 {
        config.push_str("\nfallback_providers:\n");
        for (provider, model) in active.iter().skip(1) {
            config.push_str(&format!(
                "  - provider: \"{provider}\"\n    model: \"{model}\"\n"
            ));
        }
    }

    if let Err(error) = write_config(&home, &config) {
        fail(format!("Could not write Hermes config safely: {error}"));
    }
    println!("[hermes-railway] Hermes provider configuration generated successfully.");
}

fn exec_hermes(args: impl Iterator<Item = std::ffi::OsString>) -> ! {
    let mut command = Command::new(UPSTREAM_DISPATCH);
    command.args(args);
    let error = command.exec();
    fail(format!("Could not start upstream Hermes process: {error}"));
}

fn run() {
    let mut args: Vec<_> = env::args_os().skip(1).collect();
    if args.first().and_then(|x| x.to_str()).map(|x| ["dashboard", "variables"].contains(&x)).unwrap_or(false) { args.remove(0); }
    let mode = {
        let configured = value("DEPLOY_MODE");
        if configured.is_empty() { "dashboard".to_owned() } else { configured }
    };

    match mode.as_str() {
        "dashboard" => {
            validate_dashboard();
            if let Err(error) = fs::create_dir_all(HOME) {
                fail(format!("Could not create {HOME}: {error}"));
            }
        }
        "variables" => {
            env::set_var("HERMES_HOME", HOME);
            if !has_value(&value("GEMINI_API_KEY")) && has_value(&value("GOOGLE_API_KEY")) {
                env::set_var("GEMINI_API_KEY", value("GOOGLE_API_KEY"));
            }
            generate_config();
        }
        other => fail(format!(
            "Invalid DEPLOY_MODE='{other}'. Use 'dashboard' or 'variables'."
        )),
    }

    exec_hermes(args.into_iter());
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(code) = ubuntu::dispatch(&args) { std::process::exit(if code == std::process::ExitCode::SUCCESS { 0 } else { 1 }); }
    match args.first().map(String::as_str) {
        Some("dashboard") => env::set_var("DEPLOY_MODE", "dashboard"),
        Some("variables") => env::set_var("DEPLOY_MODE", "variables"),
        Some("generate-config") => { env::set_var("DEPLOY_MODE", "variables"); generate_config(); return; },
        _ => {}
    }
    run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_ids_allow_expected_characters() {
        for model in ["gpt-oss-20b", "provider/model:v2.1", "model_name"] {
            assert!(is_valid_model_id(model));
        }
    }

    #[test]
    fn model_ids_reject_quotes_and_spaces() {
        for model in ["bad model", "bad\"model", "bad\nmodel"] {
            assert!(!is_valid_model_id(model));
        }
    }

    #[test]
    fn provider_priority_is_stable() {
        let names: Vec<_> = providers().iter().map(|p| p.name).collect();
        assert_eq!(names, ["custom:groq", "custom:mistral", "nvidia", "gemini"]);
    }

    #[test]
    fn upstream_dispatcher_is_used_for_both_runtime_modes() {
        assert_eq!(
            UPSTREAM_DISPATCH,
            "/opt/hermes/docker/entrypoint-dispatch.sh"
        );
    }

    #[test]
    fn whitespace_only_key_is_not_active() {
        assert!(!has_value(" \t\n "));
        assert!(has_value("test-key"));
    }
}
