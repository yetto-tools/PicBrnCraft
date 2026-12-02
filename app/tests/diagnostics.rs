use serde_json::Value;
use std::fs;
use std::process::Command;

#[test]
fn cli_keeps_separate_logs_for_success_and_a_reproducible_verification_failure() {
    let root = std::env::temp_dir().join(format!(
        "picbrncraft-diagnostics-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    fs::create_dir(&root).unwrap();
    let hex = root.join("verify.hex");
    // Una palabra 0x1234 en una ROM simulada que empieza en blanco.
    fs::write(&hex, ":020000003412B8\n:00000001FF\n").unwrap();

    for (command, expected_ok, event) in [("ping", true, "operation.finish"), ("verify", false, "operation.fail")] {
        let output = Command::new(env!("CARGO_BIN_EXE_PicBrnCraft"))
            .env("APPDATA", &root)
            .env("PICBRNCRAFT_LANG", "en")
            .current_dir(&root)
            .args(["cli", command, "--sim", "--chip", "16F887", "--json"])
            .arg(&hex)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(if expected_ok { 0 } else { 1 }));
        let stdout = String::from_utf8(output.stdout).unwrap();
        let result = stdout.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()).last().unwrap();
        assert_eq!(result["type"], "result");
        assert_eq!(result["ok"], expected_ok);

        let logs = fs::read_dir(root.join("PicBrnCraft").join("logs")).unwrap();
        let sessions: Vec<_> = logs
            .map(|entry| {
                fs::read_to_string(entry.unwrap().path())
                    .unwrap()
                    .lines()
                    .map(|line| serde_json::from_str::<Value>(line).unwrap())
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(sessions.len(), if expected_ok { 1 } else { 2 });
        let session = sessions.iter().find(|session| session.iter().any(|line| line["event"] == event)).unwrap();
        assert_eq!(session.first().unwrap()["event"], "session.start");
        assert_eq!(session.last().unwrap()["event"], "session.exit");
        let start = session.iter().find(|line| line["event"] == "operation.start").unwrap();
        let context = start["message"].as_str().unwrap();
        assert!(context.contains("chip=16F887 transport=simulator"));
        assert!(session.iter().any(|line| line["event"] == "operation.stage"));
        if !expected_ok {
            let failure = session.iter().find(|line| line["event"] == event).unwrap();
            assert_eq!(failure["level"], "ERROR");
            let message = failure["message"].as_str().unwrap();
            assert!(message.contains("stage=Reading configuration"));
            assert!(message.contains("ROM 0000: expected 1234, read 3FFF"));
        }
    }

    fs::remove_dir_all(root).unwrap();
}
