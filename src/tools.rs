use std::process::Command;

use gpui::SharedString;

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Sample,
    OpenFiles,
    Ports,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Sample, Tool::OpenFiles, Tool::Ports];

    pub fn title(self) -> &'static str {
        match self {
            Tool::Sample => "Sample",
            Tool::OpenFiles => "Open Files",
            Tool::Ports => "Ports",
        }
    }
}

const MAX_LINES: usize = 20_000;

pub fn run(tool: Tool, pid: u32) -> Vec<SharedString> {
    let pid_arg = pid.to_string();
    let output = match tool {
        Tool::Sample => {
            let path = std::env::temp_dir().join(format!("utop-sample-{pid}.txt"));
            let result = Command::new("/usr/bin/sample")
                .args([&pid_arg, "1", "-mayDie", "-file"])
                .arg(&path)
                .output();
            let text = std::fs::read_to_string(&path);
            let _ = std::fs::remove_file(&path);
            match (result, text) {
                (_, Ok(text)) if !text.trim().is_empty() => text,
                (Ok(output), _) => String::from_utf8_lossy(&output.stderr).into_owned(),
                (Err(error), _) => format!("Could not run sample: {error}"),
            }
        }
        Tool::OpenFiles | Tool::Ports => {
            let mut command = Command::new("/usr/sbin/lsof");
            command.args(["-n", "-P"]);
            if tool == Tool::Ports {
                command.args(["-a", "-i"]);
            }
            match command.args(["-p", &pid_arg]).output() {
                Ok(output) if !output.stdout.is_empty() => {
                    String::from_utf8_lossy(&output.stdout).into_owned()
                }
                Ok(output) => String::from_utf8_lossy(&output.stderr).into_owned(),
                Err(error) => format!("Could not run lsof: {error}"),
            }
        }
    };
    let mut lines: Vec<SharedString> = output
        .lines()
        .take(MAX_LINES)
        .map(|line| line.to_string().into())
        .collect();
    if lines.is_empty() {
        lines.push(
            match tool {
                Tool::Ports => "No open sockets.",
                Tool::OpenFiles => "No open files visible. Other users' processes need root.",
                Tool::Sample => "No sample output. Other users' processes need root.",
            }
            .into(),
        );
    }
    lines
}
