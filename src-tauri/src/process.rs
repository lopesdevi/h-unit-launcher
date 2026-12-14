use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output};

const create_no_window: u32 = 0x0800_0000;

pub struct CommandOutput {
    pub success: bool,
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

fn into_output(output: Output) -> CommandOutput {
    CommandOutput {
        success: output.status.success(),
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    }
}

pub fn run_hidden(program: &str, arguments: &[&str]) -> Result<CommandOutput, String> {
    let output = Command::new(program)
        .args(arguments)
        .creation_flags(create_no_window)
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    Ok(into_output(output))
}

pub fn powershell_literal(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn quote_native_argument(argument: &str) -> String {
    if !argument.contains(' ') {
        return argument.to_string();
    }
    format!("\"{argument}\"")
}

pub fn run_elevated(
    program: &str,
    arguments: &[String],
    directory: Option<&Path>,
) -> Result<i32, String> {
    let argument_list = arguments
        .iter()
        .map(|argument| powershell_literal(&quote_native_argument(argument)))
        .collect::<Vec<String>>()
        .join(",");
    let mut script = format!(
        "$process = Start-Process -FilePath {} -Verb RunAs -Wait -PassThru -WindowStyle Hidden",
        powershell_literal(program)
    );
    if !arguments.is_empty() {
        script.push_str(&format!(" -ArgumentList {argument_list}"));
    }
    if let Some(directory) = directory {
        script.push_str(&format!(
            " -WorkingDirectory {}",
            powershell_literal(&directory.to_string_lossy())
        ));
    }
    script.push_str("; if ($null -eq $process) { exit 1223 }; exit $process.ExitCode");

    let output = run_hidden(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &script,
        ],
    )?;
    if output.code == 1223 || !output.stderr.is_empty() && output.code != 0 {
        return Err("Elevação recusada no prompt do Windows.".to_string());
    }
    Ok(output.code)
}

pub fn is_process_running(image_name: &str) -> bool {
    let filter = format!("IMAGENAME eq {image_name}");
    let Ok(output) = run_hidden("tasklist.exe", &["/FI", &filter, "/FO", "CSV", "/NH"]) else {
        return false;
    };
    output
        .stdout
        .to_ascii_lowercase()
        .contains(&image_name.to_ascii_lowercase())
}
