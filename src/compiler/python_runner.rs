// SPDX-License-Identifier: GPL-3.0-only

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug)]
pub struct PythonRunResult {
    pub script_rel: String,
    pub ok: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub elapsed_ms: u128,
}

/// Ejecuta un script `.py` dentro de la carpeta `files/` del proyecto en un hilo secundario
/// sin bloquear la UI y sin abrir ventana de consola en Windows.
pub fn spawn_python_script(
    project_files_dir: PathBuf,
    script_rel: String,
    repaint_ctx: egui::Context,
) -> Receiver<PythonRunResult> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("typst-python-runner".to_string())
        .spawn(move || {
            let started = Instant::now();
            let res = run_python_blocking(&project_files_dir, &script_rel, started);
            let _ = tx.send(res);
            repaint_ctx.request_repaint();
        })
        .expect("No se pudo iniciar el hilo ejecutor de Python");
    rx
}

fn run_python_blocking(
    project_files_dir: &Path,
    script_rel: &str,
    started: Instant,
) -> PythonRunResult {
    let mut script_path = project_files_dir.to_path_buf();
    for part in script_rel.split('/') {
        if !part.is_empty() {
            script_path.push(part);
        }
    }

    if !script_path.is_file() {
        return PythonRunResult {
            script_rel: script_rel.to_string(),
            ok: false,
            exit_code: None,
            stdout: String::new(),
            stderr: format!("No se encontró el script '{}'", script_path.display()),
            elapsed_ms: started.elapsed().as_millis(),
        };
    }

    let work_dir = script_path.parent().unwrap_or(project_files_dir);
    let script_arg = script_path
        .file_name()
        .map(PathBuf::from)
        .unwrap_or_else(|| script_path.clone());

    #[cfg(windows)]
    let candidates: &[(&str, &[&str])] = &[("python", &[]), ("py", &["-3"]), ("python3", &[])];
    #[cfg(not(windows))]
    let candidates: &[(&str, &[&str])] = &[("python3", &[]), ("python", &[])];

    let mut last_spawn_err: Option<String> = None;

    for (bin, extra_args) in candidates {
        let mut cmd = Command::new(bin);
        cmd.current_dir(work_dir)
            .args(*extra_args)
            .arg(&script_arg)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");

        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);

        match cmd.output() {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return PythonRunResult {
                    script_rel: script_rel.to_string(),
                    ok: out.status.success(),
                    exit_code: out.status.code(),
                    stdout,
                    stderr,
                    elapsed_ms: started.elapsed().as_millis(),
                };
            }
            Err(e) => {
                last_spawn_err = Some(format!("{bin}: {e}"));
            }
        }
    }

    PythonRunResult {
        script_rel: script_rel.to_string(),
        ok: false,
        exit_code: None,
        stdout: String::new(),
        stderr: format!(
            "No se encontró un intérprete de Python en el PATH ({}).",
            last_spawn_err.unwrap_or_else(|| "python no disponible".to_string())
        ),
        elapsed_ms: started.elapsed().as_millis(),
    }
}
