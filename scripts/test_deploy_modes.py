#!/usr/bin/env python3
"""Exercise the compiled Rust launcher with fake provider credentials."""
from __future__ import annotations
import os, subprocess, sys, tempfile
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
BINARY = Path(os.environ.get("HERMES_RAILWAY_BINARY", ROOT / "rust" / "target" / "release" / "hermes-railway"))

def run_binary(args, values, home):
    env = {"PATH": os.environ.get("PATH", "/usr/bin:/bin"), "HERMES_HOME": str(home), "TZ": "UTC"}
    env.update(values)
    return subprocess.run([str(BINARY), *args], cwd=ROOT, env=env, text=True,
                          capture_output=True, check=False, timeout=15)

def require(condition, message):
    if not condition: raise AssertionError(message)

def test_missing_and_whitespace_keys_preserve_existing_config():
    for values in ({}, {"GROQ_API_KEY": "   \t  "}):
        with tempfile.TemporaryDirectory(prefix="hermes-config-test-") as temp:
            home = Path(temp); config = home / "config.yaml"
            config.write_text("model:\n  provider: nvidia\n  default: keep-existing\n", encoding="utf-8")
            result = run_binary(["generate-config"], values, home)
            require(result.returncode != 0, "missing/whitespace-only keys must be rejected")
            require("No provider API key found" in result.stderr, "missing-key error must be actionable")
            require("keep-existing" in config.read_text(encoding="utf-8"), "failed generation must preserve config")
            require(sorted(p.name for p in home.iterdir()) == ["config.yaml"], "failed generation left temp files")

def test_single_provider_configurations():
    cases = [
        ({"GROQ_API_KEY":"groq-test-secret"}, 'provider: "custom:groq"', 'default: "openai/gpt-oss-20b"', "api: https://api.groq.com/openai/v1", "key_env: GROQ_API_KEY"),
        ({"MISTRAL_API_KEY":"mistral-test-secret"}, 'provider: "custom:mistral"', 'default: "ministral-3b-latest"', "api: https://api.mistral.ai/v1", "key_env: MISTRAL_API_KEY"),
        ({"NVIDIA_API_KEY":"nvidia-test-secret"}, 'provider: "nvidia"', 'default: "nvidia/nemotron-3.5-super-vl-120b-a12b"', None, None),
        ({"GEMINI_API_KEY":"gemini-test-secret"}, 'provider: "gemini"', 'default: "gemini-4-hydrogen"', None, None),
        ({"GOOGLE_API_KEY":"google-alias-test-secret"}, 'provider: "gemini"', 'default: "gemini-4-hydrogen"', None, None),
    ]
    for values, provider_line, model_line, api_line, key_env_line in cases:
        with tempfile.TemporaryDirectory(prefix="hermes-provider-test-") as temp:
            home = Path(temp); result = run_binary(["generate-config"], values, home)
            require(result.returncode == 0, f"provider rejected ({list(values)}): {result.stderr}")
            config = home / "config.yaml"; require(config.is_file(), "config.yaml was not generated")
            content = config.read_text(encoding="utf-8")
            require(provider_line in content and model_line in content, "wrong provider/model config")
            require("fallback_providers:" not in content, "single-provider config must not have fallbacks")
            if api_line: require(api_line in content, "custom provider endpoint missing")
            if key_env_line: require(key_env_line in content, "custom provider key environment missing")
            for secret in values.values(): require(secret not in content, "API key leaked into config.yaml")
            require(config.stat().st_mode & 0o777 == 0o600, "config.yaml must be mode 0600")
            require(sorted(p.name for p in home.iterdir()) == ["config.yaml"], "successful generation left temp files")

def test_model_override_is_applied():
    with tempfile.TemporaryDirectory(prefix="hermes-model-override-test-") as temp:
        home = Path(temp)
        result = run_binary(["generate-config"], {"GROQ_API_KEY":"groq-test-secret","GROQ_MODEL":"openai/gpt-oss-120b"}, home)
        require(result.returncode == 0, f"valid override rejected: {result.stderr}")
        content = (home / "config.yaml").read_text(encoding="utf-8")
        require('default: "openai/gpt-oss-120b"' in content, "GROQ_MODEL override was not used")
        require("groq-test-secret" not in content, "provider secret leaked into config.yaml")

def test_unsafe_model_id_is_rejected():
    with tempfile.TemporaryDirectory(prefix="hermes-invalid-model-test-") as temp:
        home = Path(temp)
        result = run_binary(["generate-config"], {"NVIDIA_API_KEY":"nvidia-test-secret","NVIDIA_MODEL":'bad-model"quote'}, home)
        require(result.returncode != 0, "unsafe model ID must be rejected")
        require("Invalid model ID" in result.stderr, "invalid-model error must be explained")
        require(not (home / "config.yaml").exists() and not list(home.iterdir()), "invalid model left files")

def test_provider_priority_and_fallback_order():
    values = {"GEMINI_API_KEY":"gemini-test-secret","NVIDIA_API_KEY":"nvidia-test-secret",
              "MISTRAL_API_KEY":"mistral-test-secret","GROQ_API_KEY":"groq-test-secret"}
    with tempfile.TemporaryDirectory(prefix="hermes-provider-order-test-") as temp:
        home = Path(temp); result = run_binary(["generate-config"], values, home)
        require(result.returncode == 0, f"provider combination rejected: {result.stderr}")
        content = (home / "config.yaml").read_text(encoding="utf-8")
        require('provider: "custom:groq"' in content, "Groq must be primary")
        expected = [
            '  - provider: "custom:mistral"\n    model: "ministral-3b-latest"',
            '  - provider: "nvidia"\n    model: "nvidia/nemotron-3.5-super-vl-120b-a12b"',
            '  - provider: "gemini"\n    model: "gemini-4-hydrogen"',
        ]
        positions = [content.find(x) for x in expected]
        require(all(x >= 0 for x in positions) and positions == sorted(positions), "fallback order is incorrect")
        for secret in values.values(): require(secret not in content, "provider secret leaked into config.yaml")

def test_dashboard_requires_strong_configuration():
    with tempfile.TemporaryDirectory(prefix="hermes-dashboard-test-") as temp:
        home = Path(temp)
        missing = run_binary(["dashboard"], {}, home)
        require(missing.returncode != 0 and "Set USERNAME" in missing.stderr, "Dashboard must reject missing credentials")
        weak = run_binary(["dashboard"], {"USERNAME":"operator","PASSWORD":"test-password","SECRET":"too-short"}, home)
        require(weak.returncode != 0 and "at least 32 characters" in weak.stderr, "Dashboard must reject a short SECRET")

def main():
    if not BINARY.is_file():
        print(f"Rust launcher not found at {BINARY}. Run cargo build --release --locked first.", file=sys.stderr)
        return 2
    tests = [test_missing_and_whitespace_keys_preserve_existing_config, test_single_provider_configurations,
             test_model_override_is_applied, test_unsafe_model_id_is_rejected,
             test_provider_priority_and_fallback_order, test_dashboard_requires_strong_configuration]
    for test in tests: test(); print(f"PASS: {test.__name__}")
    print(f"All {len(tests)} Rust launcher smoke-test groups passed.")
    return 0

if __name__ == "__main__": raise SystemExit(main())
