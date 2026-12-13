#!/usr/bin/env python3
"""Static repository checks for the Rust-powered Hermes Railway template."""
from __future__ import annotations
import json, re, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
ERRORS = []
VERSION = "1.0.2"
REQUIRED = [
    ".gitignore","CONTRIBUTING.md","Dockerfile","LICENSE","README.md","README.en.md","SECURITY.md","railway.json",
    ".github/workflows/validate.yml","docs/RAILWAY-IAC-MIGRATION.md","docs/RUST-MIGRATION.md","docs/SOURCES.md",
    "docs/PANDUAN-DEPLOY-RAILWAY.md","docs/brand.svg","docs/hero.id.svg","docs/hero.en.svg","docs/architecture.svg",
    "rust/Cargo.toml","rust/Cargo.lock","rust/src/main.rs","rust/src/ubuntu.rs","scripts/check_docs.py",
    "scripts/test_deploy_modes.py","scripts/validate_repo.py","ubuntu/Dockerfile","ubuntu/entrypoint.sh",
    "ubuntu/start-hermes","ubuntu/hermes-troubleshoot","ubuntu/system-banner.sh","ubuntu/README.md",
    "variables/README.md","variables/railway-entrypoint.sh","variables/generate-config.sh",
    "env-examples/dashboard.railway.example","env-examples/railway-variables.example","env-examples/ubuntu.railway.example",
]
for path in REQUIRED:
    if not (ROOT/path).is_file(): ERRORS.append(f"Missing required file: {path}")
def read(path):
    p=ROOT/path
    return p.read_text(encoding="utf-8") if p.is_file() else ""

try:
    cfg=json.loads(read("railway.json"))
    if cfg.get("build",{}).get("builder")!="DOCKERFILE": ERRORS.append("railway.json must use DOCKERFILE builder")
    if "dockerfilePath" in cfg.get("build",{}): ERRORS.append("Root railway.json must not pin one Dockerfile for all services")
    if cfg.get("deploy",{}).get("restartPolicyType")!="ON_FAILURE": ERRORS.append("railway.json must restart failed containers")
except (json.JSONDecodeError,OSError) as e: ERRORS.append(f"Invalid railway.json: {e}")

root=read("Dockerfile"); ubuntu=read("ubuntu/Dockerfile")
for token in ("FROM rust:1-bookworm AS rust-builder","COPY rust/Cargo.lock ./Cargo.lock","cargo build --locked --release",f"FROM nousresearch/hermes-agent:v{VERSION}"):
    if token not in root: ERRORS.append(f"Root Dockerfile missing: {token}")
for token in ("FROM rust:1-bookworm AS rust-builder","COPY rust/Cargo.lock ./Cargo.lock","cargo build --locked --release",
              f"ARG HERMES_VERSION={VERSION}","tini",'ENTRYPOINT ["/usr/bin/tini", "-g", "--", "/usr/local/bin/hermes-railway", "ubuntu"]'):
    if token not in ubuntu: ERRORS.append(f"Ubuntu Dockerfile missing: {token}")

main_rs=read("rust/src/main.rs")
for token in ("validate_dashboard","generate_config","write_config","create_new(true)",".mode(0o600)","UPSTREAM_DISPATCH","/opt/hermes/docker/entrypoint-dispatch.sh","fallback_providers:",
              "GROQ_API_KEY","MISTRAL_API_KEY","NVIDIA_API_KEY","GEMINI_API_KEY","GOOGLE_API_KEY","Invalid DEPLOY_MODE"):
    if token not in main_rs: ERRORS.append(f"Rust launcher missing behavior: {token}")
ubuntu_rs=read("rust/src/ubuntu.rs")
for token in ("fn gateway(","fn watcher(","fn relocate(","fn copy_dir(","file_type().is_symlink()","symlink(target",
              ".stderr(Stdio::piped())","forward_ttyd_stderr","redact_ttyd_line","GATEWAY_PROCESS_PATTERN","hermes gateway run$",".spawn()","child.wait()","HERMES_AUTOSTART","flock"):
    if token not in ubuntu_rs: ERRORS.append(f"Rust Ubuntu runtime missing behavior: {token}")
if ".exec()" in ubuntu_rs: ERRORS.append("Ubuntu Rust launcher must stay alive while ttyd and supervisor threads run")
if '"^hermes gateway run$"' in ubuntu_rs:
    ERRORS.append("Gateway reload pattern must match the Python console-script path, not only an argv[0] of 'hermes'")
if 'const UPSTREAM_INIT: &str = "/init"' in main_rs or "UPSTREAM_WRAPPER" in main_rs:
    ERRORS.append("Root launcher must use upstream entrypoint-dispatch.sh rather than bypassing the dispatcher")

wrappers={
 "railway-entrypoint.sh":"/usr/local/bin/hermes-railway",
 "dashboard-entrypoint.sh":"/usr/local/bin/hermes-railway dashboard",
 "variables/railway-entrypoint.sh":"/usr/local/bin/hermes-railway variables",
 "variables/generate-config.sh":"/usr/local/bin/hermes-railway generate-config",
 "ubuntu/entrypoint.sh":"/usr/local/bin/hermes-railway ubuntu",
 "ubuntu/start-hermes":"/usr/local/bin/hermes-railway start",
 "ubuntu/hermes-troubleshoot":"/usr/local/bin/hermes-railway troubleshoot",
}
for path,token in wrappers.items():
    if token not in read(path): ERRORS.append(f"{path} must delegate to Rust launcher")

workflow=read(".github/workflows/validate.yml")
for token in ("cargo test --locked","cargo build --release --locked","python scripts/validate_repo.py",
              "python scripts/check_docs.py","python scripts/test_deploy_modes.py","docker build"):
    if token not in workflow: ERRORS.append(f"CI workflow missing: {token}")

for path in ("README.md","README.en.md"):
    doc=read(path).lower()
    if path=="README.md" and "volume berbeda untuk setiap service" not in doc: ERRORS.append("README.md must require separate service volumes")
    if path=="README.en.md" and "different railway volume for each service" not in doc: ERRORS.append("README.en.md must require separate service volumes")
    if "internet" not in doc or "password" not in doc: ERRORS.append(f"{path} must warn about public Dashboard exposure")
    if "<h1>hermes agent railway</h1>" not in doc: ERRORS.append(f"{path} missing explicit title")
    if "docs/sources.md" not in doc: ERRORS.append(f"{path} must link sources")
    if "img.shields.io/badge/validation-configured-" not in doc: ERRORS.append(f"{path} missing validation badge")
    if "img.shields.io/badge/project_license-mit-" not in doc or 'href="license"' not in doc: ERRORS.append(f"{path} missing MIT badge/link")
    if "january 1, 2027" not in doc and "1 januari 2027" not in doc: ERRORS.append(f"{path} missing current Railway cutoff")

iac=read("docs/RAILWAY-IAC-MIGRATION.md")
for token in (".railway/railway.ts","railway config pull --force","railway config plan","railway config apply","1 Januari 2027"):
    if token not in iac: ERRORS.append(f"Railway IaC guide missing: {token}")
if "railway config migrate" in iac.lower(): ERRORS.append("Do not document nonexistent config migrate command")
if "ketiga service" not in iac.lower(): ERRORS.append("IaC guide must preserve all three services")

for path in ("README.md","README.en.md","docs/PANDUAN-DEPLOY-RAILWAY.md","docs/SOURCES.md","ubuntu/README.md"):
    content=read(path)
    if "0.23.1" in content or "0.23.6" in content: ERRORS.append(f"{path} still references the previous Hermes release")
    if VERSION not in content: ERRORS.append(f"{path} must document Hermes {VERSION}")

for token in ("NousResearch/hermes-agent","MIT License","Railway","Telegram Bot API","Discord Developer Documentation","License scope and trademarks","brand.svg"):
    if token not in read("docs/SOURCES.md"): ERRORS.append(f"Missing source/attribution topic: {token}")
if ".env" not in read(".gitignore"): ERRORS.append(".gitignore must exclude environment files")
for path in ("env-examples/dashboard.railway.example","env-examples/railway-variables.example","env-examples/ubuntu.railway.example"):
    content=read(path)
    if re.search(r"(?im)^(?:GROQ|MISTRAL|NVIDIA|GEMINI|GOOGLE)_API_KEY=.{8,}$",content): ERRORS.append(f"Possible live provider key in {path}")
    if re.search(r"(?im)^TELEGRAM_BOT_TOKEN=\S{20,}$",content): ERRORS.append(f"Possible live Telegram token in {path}")
tests=read("scripts/test_deploy_modes.py")
for token in ("test_missing_and_whitespace_keys_preserve_existing_config","test_single_provider_configurations","test_model_override_is_applied",
              "test_unsafe_model_id_is_rejected","test_provider_priority_and_fallback_order","test_dashboard_requires_strong_configuration","HERMES_RAILWAY_BINARY"):
    if token not in tests: ERRORS.append(f"Missing Rust launcher smoke test: {token}")
if ERRORS:
    print("Validation FAILED:")
    for error in ERRORS: print(f"- {error}")
    sys.exit(1)
print("Validation OK: Rust build, supervisor lifetime, symlink-safe relocation, ttyd log redaction, deploy modes, upstream pin, Railway migration, docs and secret checks.")
print("Static checks do not replace Docker runtime or live Railway/provider tests.")
