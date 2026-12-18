use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

type Traffic = HashMap<u32, (u64, u64)>;

pub struct NetMonitor {
    pending: Arc<Mutex<Traffic>>,
    child: Option<Child>,
}

impl NetMonitor {
    pub fn start() -> Self {
        let pending: Arc<Mutex<Traffic>> = Arc::default();
        let child = Command::new("/usr/bin/nettop")
            .args(["-P", "-x", "-n", "-d", "-L", "0", "-s", "1", "-J", "bytes_in,bytes_out"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .map(|mut child| {
                if let Some(stdout) = child.stdout.take() {
                    let pending = pending.clone();
                    std::thread::spawn(move || read(stdout, pending));
                }
                child
            });
        Self { pending, child }
    }

    pub fn drain(&self, into: &mut Traffic) {
        into.clear();
        if let Ok(mut pending) = self.pending.lock() {
            std::mem::swap(&mut *pending, into);
        }
    }
}

impl Drop for NetMonitor {
    fn drop(&mut self) {
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn read(stdout: impl std::io::Read, pending: Arc<Mutex<Traffic>>) {
    let mut blocks = 0;
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else {
            break;
        };
        if line.starts_with(',') {
            blocks += 1;
            continue;
        }
        if blocks < 2 {
            continue;
        }
        let mut fields = line.trim_end_matches(',').rsplitn(3, ',');
        let (Some(sent), Some(received), Some(process)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (Ok(sent), Ok(received)) = (sent.parse::<u64>(), received.parse::<u64>()) else {
            continue;
        };
        if sent == 0 && received == 0 {
            continue;
        }
        let Some(pid) = process.rsplit('.').next().and_then(|pid| pid.parse().ok()) else {
            continue;
        };
        if let Ok(mut pending) = pending.lock() {
            let entry = pending.entry(pid).or_default();
            entry.0 += received;
            entry.1 += sent;
        }
    }
}
