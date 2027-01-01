//! Commands that tyr shows, run by the shells of this system.

use super::*;
use std::process::Command;

/// The shells a user may paste a command into.
#[cfg(windows)]
fn shells() -> Vec<&'static str> {
    // PowerShell 7 is not part of Windows.
    let there = |s: &&str| {
        Command::new(s)
            .args(["-NoProfile", "-Command", "exit 0"])
            .output()
    };
    let newer = ["pwsh"].into_iter().filter(|s| there(s).is_ok());
    ["cmd", "powershell"].into_iter().chain(newer).collect()
}

/// `shell` made to run `line`; `dir`: a folder for its files.
#[cfg(windows)]
fn run(shell: &str, line: &str, dir: &std::path::Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new(shell);
    if shell == "cmd" {
        // As typed: with `/s` the outer quotes alone go.
        c.raw_arg(format!("/d /s /c \"{line}\""));
        return c;
    }
    // Windows PowerShell reads a file without the mark in the system's code page.
    let script = dir.join("line.ps1");
    std::fs::write(&script, format!("\u{feff}{line}\r\nexit $LASTEXITCODE\r\n")).unwrap();
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script);
    c
}

#[cfg(not(windows))]
fn shells() -> Vec<&'static str> {
    vec!["sh"]
}

#[cfg(not(windows))]
fn run(shell: &str, line: &str, _: &std::path::Path) -> Command {
    let mut c = Command::new(shell);
    c.args(["-c", line]);
    c
}

/// <tyr-item id="27bd311a-02ec-4686-b304-0c5ae882dea3" type="integrationtest">
/// A command with the words tyr writes, run by the shells of the system (`cmd.exe`, Windows
/// PowerShell and PowerShell 7 on Windows, `sh` elsewhere), gives tyr exactly those words: a
/// title and a text set so are those set without a shell, for spaces, quotes, `$`, a backtick, a
/// variable's name between `%`, `&`, `|` and a `\` at the end, and nothing else is run.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn shells_hand_over_the_words_shown() {
    let project = || {
        let d = market_project();
        (d.path().join("reqs.md"), d)
    };
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_tyr"));
    let old = std::env::var_os("PATH").unwrap_or_default();
    let dirs = [bin.parent().unwrap().to_path_buf()];
    let path = std::env::join_paths(dirs.into_iter().chain(std::env::split_paths(&old))).unwrap();
    // Its titles are set without a shell in between.
    let (direct_file, direct) = project();
    let scratch = tempfile::tempdir().unwrap();
    let all: Vec<_> = shells().into_iter().map(|s| (s, project())).collect();
    for word in [
        "plain",
        "it's two words",
        "the \"on\" lamp & echo x> stray.txt",
        "a \"b\" | c",
        "costs $HOME $(echo x> stray.txt) $5",
        "`tyr check` & more",
        "100 %PATH% of %OS%",
        "“curly” quotes",
        "C:\\My reqs\\",
        "a \\\"b\\\\\" c",
        "HEAD^ @{u} !",
        "-a.b",
    ] {
        let text = format!("Of {word}");
        let title = format!("--title={word}");
        let want = tyr(direct.path(), &["set", "R-1", &title, "--text", &text]);
        assert_eq!(want.code, 0, "{word}: {}", want.stderr);
        let read = |f: &std::path::Path| {
            let text = std::fs::read_to_string(f).unwrap();
            // The ids are new in each project.
            let lines = text.lines().filter(|l| !l.contains("<tyr-item id="));
            lines.map(str::to_string).collect::<Vec<_>>()
        };
        let line = tyr_core::words!(
            "tyr set R-1 {} --text {}",
            tyr_core::api::flag_word("--title", word),
            tyr_core::api::command_word(&text)
        );
        let line = line.text().unwrap();
        for (shell, (file, d)) in &all {
            let out = run(shell, line, scratch.path())
                .current_dir(d.path())
                .env("PATH", &path)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{shell}: {line}: {said}");
            assert_eq!(read(file), read(&direct_file), "{shell}: {line}");
            assert!(!d.path().join("stray.txt").exists(), "{shell}: {line}");
        }
    }
}
