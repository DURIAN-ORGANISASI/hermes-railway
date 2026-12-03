use std::{env, fs, path::{Path, PathBuf}, process::{Command, ExitCode}, thread, time::Duration};
use std::os::unix::process::CommandExt;
fn val(k:&str,d:&str)->String{env::var(k).unwrap_or_else(|_|d.to_string())}
fn die(s:&str)->!{eprintln!("[hermes-railway] {s}");std::process::exit(1)}
fn relocate(src:&Path,dst:&Path)->Result<(),String>{
 if let Some(p)=src.parent(){fs::create_dir_all(p).map_err(|e|e.to_string())?}
 if let Some(p)=dst.parent(){fs::create_dir_all(p).map_err(|e|e.to_string())?}
 if let Ok(m)=fs::symlink_metadata(src){
  if m.file_type().is_symlink(){let t=fs::read_link(src).map_err(|e|e.to_string())?;if t==dst{fs::create_dir_all(dst).map_err(|e|e.to_string())?;return Ok(())}return Err(format!("{} points to unexpected path {}",src.display(),t.display()))}
  if !m.is_dir(){return Err(format!("{} is not a directory",src.display()))}
  fs::create_dir_all(dst).map_err(|e|e.to_string())?;copy_dir(src,dst)?;fs::remove_dir_all(src).map_err(|e|e.to_string())?;
 }else{fs::create_dir_all(dst).map_err(|e|e.to_string())?}
 std::os::unix::fs::symlink(dst,src).map_err(|e|e.to_string())
}
fn copy_dir(a:&Path,b:&Path)->Result<(),String>{for e in fs::read_dir(a).map_err(|e|e.to_string())?{let e=e.map_err(|e|e.to_string())?;let s=e.path();let d=b.join(e.file_name());let t=e.file_type().map_err(|e|e.to_string())?;if t.is_dir(){fs::create_dir_all(&d).map_err(|e|e.to_string())?;copy_dir(&s,&d)?}else if t.is_file(){fs::copy(&s,&d).map_err(|e|e.to_string())?;}}Ok(())}
fn gateway(home:PathBuf){loop{if !home.join("config.yaml").is_file(){eprintln!("Hermes config not found; waiting for setup.");thread::sleep(Duration::from_secs(5));continue}let s=Command::new("flock").arg("-n").arg(home.join(".gateway.lock")).args(["hermes","gateway","run"]).status();eprintln!("Gateway exited ({s:?}); retrying.");thread::sleep(Duration::from_secs(5));}}
fn hash(b:&[u8])->u64{b.iter().fold(14695981039346656037u64,|h,x|(h^*x as u64).wrapping_mul(1099511628211))}
fn watcher(home:PathBuf){thread::spawn(move||{let p=home.join("config.yaml");let mut old=0;loop{if let Ok(b)=fs::read(&p){let n=hash(&b);if old!=0&&old!=n{let _=Command::new("pkill").args(["-f","^hermes gateway run$"]).status();}old=n;}thread::sleep(Duration::from_secs(5));}});}
fn ubuntu()->!{
 let user=val("TERMINAL_USER","");let pass=val("TERMINAL_PASSWORD","");
 if user.is_empty(){die("Set TERMINAL_USER in Railway Variables")}if user.contains(':'){die("TERMINAL_USER must not contain colon")}if pass.len()<16{die("TERMINAL_PASSWORD must be at least 16 characters")}
 let home=PathBuf::from(val("HERMES_HOME","/opt/data"));let rt=PathBuf::from(val("HERMES_RUNTIME_DIR","/usr/local/share/hermes-tools"));
 env::set_var("HERMES_HOME",&home);env::set_var("HERMES_RUNTIME_DIR",&rt);env::set_var("UV_CACHE_DIR",val("UV_CACHE_DIR","/tmp/uv-cache"));
 for (a,b) in [(home.join("cache/partials"),rt.join("cache/partials")),(home.join("tools"),rt.join("tools")),(home.join("cache/uv"),rt.join("cache/uv")),(home.join("installs"),rt.join("installs"))]{if let Err(e)=relocate(&a,&b){die(&format!("Storage relocation failed: {e}"))}}
 for p in [&home,Path::new("/data"),rt.as_path()]{if let Err(e)=fs::create_dir_all(p){die(&e.to_string())}}
 if ["true","1"].contains(&val("HERMES_AUTOSTART","true").as_str()){let h=home.clone();thread::spawn(move||gateway(h));watcher(home);}
 let port=val("PORT","8080");let credential=format!("{user}:{pass}");
 let e=Command::new("/usr/local/bin/ttyd").args(["--port",&port,"--credential",&credential,"--writable","--cwd","/data","bash","--login"]).exec();die(&format!("Cannot start ttyd: {e}"));
}
fn start()->ExitCode{let h=val("HERMES_HOME","/opt/data");let _=fs::create_dir_all(&h);match Command::new("flock").args(["-n",&format!("{h}/.gateway.lock"),"--","hermes","gateway","run"]).status(){Ok(s)=>ExitCode::from(s.code().unwrap_or(1) as u8),Err(e)=>{eprintln!("{e}");ExitCode::FAILURE}}}
fn banner(){let os=fs::read_to_string("/etc/os-release").unwrap_or_default();let p=os.lines().find(|l|l.starts_with("PRETTY_NAME=")).unwrap_or("PRETTY_NAME=Ubuntu");println!("{} | {} | {} | Hermes Agent",p.trim_start_matches("PRETTY_NAME="),val("HOSTNAME","railway"),val("TZ","UTC"));}
fn troubleshoot()->ExitCode{let h=val("HERMES_HOME","/opt/data");if !Path::new(&h).join("config.yaml").is_file(){println!("config.yaml not found. Run hermes setup first.");return ExitCode::SUCCESS}let _=Command::new("hermes").args(["gateway","status"]).status();for u in ["https://api.telegram.org","https://discord.com/api/v10/gateway"]{let o=Command::new("curl").args(["-sS","-o","/dev/null","-w","%{http_code}","--max-time","10",u]).output();println!("{u}: {}",o.map(|x|String::from_utf8_lossy(&x.stdout).to_string()).unwrap_or_else(|_|"FAILED".into()));}ExitCode::SUCCESS}
pub fn dispatch(a:&[String])->Option<ExitCode>{match a.first().map(String::as_str){Some("ubuntu")=>ubuntu(),Some("start")=>Some(start()),Some("banner")=>{banner();Some(ExitCode::SUCCESS)},Some("troubleshoot")=>Some(troubleshoot()),_=>None}}
