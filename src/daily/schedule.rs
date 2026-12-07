//! Generate native user-session startup jobs. Installation is explicit.
use super::*;
use clap::ValueEnum;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Platform {
    Auto,
    Windows,
    Linux,
    Macos,
}
impl Platform {
    fn host() -> Result<Self> {
        match std::env::consts::OS {
            "windows" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "macos" => Ok(Self::Macos),
            _ => Err("native scheduling supports Windows, Linux and macOS".into()),
        }
    }
}
#[derive(clap::Args)]
pub struct Args {
    #[arg(long, default_value = "ecdlp-daily.json")]
    config: PathBuf,
    #[arg(long, default_value = "daily-schedule")]
    out_dir: PathBuf,
    #[arg(long, value_enum, default_value = "auto")]
    platform: Platform,
    /// Register and start the generated job in this user's native scheduler
    #[arg(long)]
    install: bool,
    /// Explicitly replace this profile's existing generated file / scheduler entry
    #[arg(long)]
    replace: bool,
}
fn text_path(path: &Path) -> Result<String> {
    let text = path
        .to_str()
        .ok_or("scheduler paths must be valid Unicode")?;
    if text.chars().any(char::is_control) {
        return Err("scheduler paths cannot contain control characters".into());
    }
    // PowerShell 5 and native scheduler command parsers need ordinary Windows paths.
    Ok(if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(text).to_owned()
    })
}
fn ps(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
fn windows_argument(text: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for ch in text.chars() {
        if ch == '\\' {
            slashes += 1;
            continue;
        }
        if ch == '"' {
            out.push_str(&"\\".repeat(slashes * 2 + 1));
            out.push('"');
        } else {
            out.push_str(&"\\".repeat(slashes));
            out.push(ch);
        }
        slashes = 0;
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn unit(text: &str, command: bool) -> String {
    // Path-valued directives use the literal remainder of the assignment;
    // unlike ExecStart, their callbacks do not remove quotes or C escapes.
    if !command {
        return text.replace('%', "%%");
    }
    let mut text = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    if command {
        text = text.replace('$', "$$");
    }
    format!("\"{text}\"")
}
fn render(
    platform: Platform,
    binary: &Path,
    config_path: &Path,
    config: &Config,
    replace: bool,
) -> Result<(String, String)> {
    let binary = text_path(binary)?;
    let path = text_path(config_path)?;
    let dir = text_path(
        config_path
            .parent()
            .ok_or("configuration has no parent directory")?,
    )?;
    let root = config.root(config_path);
    let stdout = text_path(&root.join("scheduler.stdout.log"))?;
    let stderr = text_path(&root.join("scheduler.stderr.log"))?;
    let name = format!("ecdlp-live-{}", config.handle);
    let arguments = [&binary, "daily", "run", "--config", &path];
    Ok(match platform {
        Platform::Windows => {
            let invocation = format!("& {} 1>> {} 2>> {}; exit $LASTEXITCODE",
                arguments.iter().map(|a| ps(a)).collect::<Vec<_>>().join(" "), ps(&stdout), ps(&stderr));
            let command = format!("-NoProfile -NonInteractive -WindowStyle Hidden -Command {}", windows_argument(&invocation));
            (format!("install-{name}.ps1"), format!(r#"# Generated native daily-run registration. Runs under the current logged-in user.
$ErrorActionPreference = 'Stop'
$TaskName = {task}
New-Item -ItemType Directory -Force -Path {root} | Out-Null
$User = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
$Action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" -Argument {command} -WorkingDirectory {dir}
$Trigger = New-ScheduledTaskTrigger -AtLogOn -User $User
$Principal = New-ScheduledTaskPrincipal -UserId $User -LogonType Interactive -RunLevel Limited
$Settings = New-ScheduledTaskSettingsSet -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1) -StartWhenAvailable
Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Principal $Principal -Settings $Settings -Description 'Native ecdlp.live daily runner; UTC timing is managed by the participant' {force} | Out-Null
Start-ScheduledTask -TaskName $TaskName
Write-Host "Registered and started $TaskName. Keep the user logged in and the machine awake for midnight UTC."
"#, task=ps(&name),root=ps(&text_path(&root)?),command=ps(&command),dir=ps(&dir),force=if replace {"-Force"} else {""}))
        }
        Platform::Linux => (format!("{name}.service"), format!(
            "[Unit]\nDescription=ecdlp.live daily runner for {}\nAfter=network-online.target\nWants=network-online.target\n\n[Service]\nType=exec\nWorkingDirectory={}\nExecStart={}\nRestart=on-failure\nRestartSec=30\nKillMode=control-group\nTimeoutStopSec=15\nStandardOutput=append:{}\nStandardError=append:{}\n\n[Install]\nWantedBy=default.target\n",
            config.handle,unit(&format!("{dir}/."),false),arguments.iter().map(|a|unit(a,true)).collect::<Vec<_>>().join(" "),unit(&stdout,false),unit(&stderr,false))),
        Platform::Macos => {
            let label = format!("live.ecdlp.{}",config.handle);
            (format!("{label}.plist"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>{label}</string>\n<key>ProgramArguments</key><array>{args}</array>\n<key>WorkingDirectory</key><string>{dir}</string>\n<key>RunAtLoad</key><true/>\n<key>KeepAlive</key><true/>\n<key>ThrottleInterval</key><integer>30</integer>\n<key>StandardOutPath</key><string>{stdout}</string>\n<key>StandardErrorPath</key><string>{stderr}</string>\n</dict></plist>\n",
                label=xml(&label),args=arguments.iter().map(|a|format!("<string>{}</string>",xml(a))).collect::<String>(),dir=xml(&dir),stdout=xml(&stdout),stderr=xml(&stderr)))
        }
        Platform::Auto => unreachable!(),
    })
}
fn execute(command: &mut Process) -> Result<()> {
    if !command.status()?.success() {
        return Err(format!("native scheduler command failed: {command:?}").into());
    }
    Ok(())
}
pub fn run(args: Args) -> Result<()> {
    let (config, path) = load(&args.config)?;
    let host = Platform::host()?;
    let platform = if args.platform == Platform::Auto {
        host
    } else {
        args.platform
    };
    if args.install && platform != host {
        return Err("installation requires this machine's native platform".into());
    }
    let (filename, contents) = render(
        platform,
        &std::env::current_exe()?,
        &path,
        &config,
        args.replace,
    )?;
    fs::create_dir_all(&args.out_dir)?;
    let output = args.out_dir.join(&filename);
    let mut file = File::options()
        .write(true)
        .create_new(!args.replace)
        .create(args.replace)
        .truncate(args.replace)
        .open(&output)?;
    use std::io::Write;
    file.write_all(contents.as_bytes())?;
    file.sync_all()?;
    drop(file);
    let output = output.canonicalize()?;
    println!(
        "Generated {}. No scheduler entry is changed without --install.",
        output.display()
    );
    if !args.install {
        return Ok(());
    }
    fs::create_dir_all(config.root(&path))?;
    match platform {
        Platform::Windows => execute(
            Process::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(output),
        )?,
        Platform::Linux => {
            let mut link = Process::new("systemctl");
            link.args(["--user", "link"]);
            if args.replace {
                link.arg("--force");
            }
            execute(link.arg(output))?;
            execute(Process::new("systemctl").args(["--user", "daemon-reload"]))?;
            execute(Process::new("systemctl").args(["--user", "enable", "--now", &filename]))?;
        }
        Platform::Macos => {
            let home =
                std::env::var_os("HOME").ok_or("HOME is not defined for this login session")?;
            let agents = PathBuf::from(home).join("Library/LaunchAgents");
            fs::create_dir_all(&agents)?;
            let target = agents.join(filename);
            let mut file = File::options()
                .write(true)
                .create_new(!args.replace)
                .create(args.replace)
                .truncate(args.replace)
                .open(&target)?;
            file.write_all(contents.as_bytes())?;
            file.sync_all()?;
            drop(file);
            let result = Process::new("/usr/bin/id").arg("-u").output()?;
            if !result.status.success() {
                return Err("cannot determine the current launchd user".into());
            }
            let uid: u32 = String::from_utf8(result.stdout)?.trim().parse()?;
            let domain = format!("gui/{uid}");
            let service = format!("{domain}/live.ecdlp.{}", config.handle);
            if args.replace
                && Process::new("launchctl")
                    .args(["print", &service])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()?
                    .success()
            {
                execute(Process::new("launchctl").args(["bootout", &service]))?;
            }
            execute(
                Process::new("launchctl")
                    .args(["bootstrap", &domain])
                    .arg(target),
            )?;
        }
        Platform::Auto => unreachable!(),
    }
    println!(
        "Installed and started the daily runner. Submission {}.",
        if config.submit { "enabled" } else { "disabled" }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schedule_rendering_preserves_literal_arguments_and_login_scope() {
        let config = super::super::tests::test_config();
        let binary = Path::new("/tools/a'b $HOME %u &/participant");
        let path = Path::new("/config/a'b $USER %i &/daily.json");
        let (_, windows) = render(Platform::Windows, binary, path, &config, false).unwrap();
        assert!(windows.contains("-WindowStyle Hidden"));
        assert!(windows.contains("-LogonType Interactive -RunLevel Limited"));
        assert!(!windows.contains("-Description 'Native ecdlp.live daily runner; UTC timing is managed by the participant' -Force"));
        assert!(windows.contains("a''''b"));
        let (_, linux) = render(Platform::Linux, binary, path, &config, false).unwrap();
        assert!(linux.contains("$$HOME %%u"));
        assert!(linux.contains("KillMode=control-group"));
        assert!(linux.contains("WorkingDirectory=/config/a'b $USER %%i &/.\n"));
        assert!(!linux.contains("StandardOutput=append:\""));
        let (_, mac) = render(Platform::Macos, binary, path, &config, false).unwrap();
        assert!(mac.contains("a&apos;b $HOME %u &amp;"));
        assert!(mac.contains("<key>RunAtLoad</key><true/>"));
        assert!(text_path(Path::new("bad\npath")).is_err());
    }
}
