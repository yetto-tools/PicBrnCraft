use serde_json::Value;
use std::fs;
use std::process::Command;

#[test]
fn cli_keeps_separate_logs_for_success_an_empty_chip_and_a_reproducible_failure() {
    let root = std::env::temp_dir().join(format!(
        "picbrncraft-diagnostics-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    fs::create_dir(&root).unwrap();
    let hex = root.join("verify.hex");
    // Una palabra 0x1234 y una ROM simulada que empieza en blanco: verificar dice que el chip está vacío, no que falló.
    fs::write(&hex, ":020000003412B8\n:00000001FF\n").unwrap();

    // El fallo reproducible sin hardware: un puerto que no existe.
    let cases: [(&str, [&str; 2], bool, &str, &str); 3] = [
        ("ping", ["--sim", ""], true, "operation.finish", "transport=simulator"),
        ("verify", ["--sim", ""], true, "operation.finish", "transport=simulator"),
        ("ping", ["--port", "NO_SUCH_PORT_XYZ"], false, "operation.fail", "transport=NO_SUCH_PORT_XYZ"),
    ];
    for (index, (command, extra, expected_ok, event, transport)) in cases.into_iter().enumerate() {
        let output = Command::new(env!("CARGO_BIN_EXE_PicBrnCraft"))
            .env("APPDATA", &root)
            .env("PICBRNCRAFT_LANG", "en")
            .current_dir(&root)
            .args(["cli", command, "--chip", "16F887", "--json"])
            .args(extra.iter().filter(|a| !a.is_empty()))
            .arg(&hex)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(if expected_ok { 0 } else { 1 }));
        let stdout = String::from_utf8(output.stdout).unwrap();
        let result = stdout.lines().map(|line| serde_json::from_str::<Value>(line).unwrap()).next_back().unwrap();
        assert_eq!(result["type"], "result");
        assert_eq!(result["ok"], expected_ok);

        // Un archivo de registro por sesión; sus nombres empiezan por la hora, así que el último es el de esta orden.
        let mut files: Vec<_> = fs::read_dir(root.join("PicBrnCraft").join("logs")).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        assert_eq!(files.len(), index + 1);
        let session: Vec<Value> =
            fs::read_to_string(files.last().unwrap()).unwrap().lines().map(|line| serde_json::from_str::<Value>(line).unwrap()).collect();
        assert_eq!(session.first().unwrap()["event"], "session.start");
        assert!(session.first().unwrap()["message"].as_str().unwrap().contains("build="), "el registro dice con qué compilación se hizo");
        assert_eq!(session.last().unwrap()["event"], "session.exit");
        assert!(session.iter().any(|line| line["event"] == event), "{event} en {session:?}");
        let start = session.iter().find(|line| line["event"] == "operation.start").unwrap();
        let context = start["message"].as_str().unwrap();
        assert!(context.contains(&format!("chip=16F887 {transport}")), "{context}");
        if command == "verify" {
            assert!(result["message"].as_str().unwrap().contains("empty"), "{result}");
            assert!(session.iter().any(|line| line["message"].as_str().is_some_and(|m| m.contains("The chip has no program"))));
        }
        if !expected_ok {
            let failure = session.iter().find(|line| line["event"] == event).unwrap();
            assert_eq!(failure["level"], "ERROR");
            assert!(failure["message"].as_str().unwrap().contains("stage=open"));
        } else if command == "ping" {
            assert!(session.iter().any(|line| line["event"] == "operation.stage"));
        }
    }

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cli_refuses_a_config2_the_board_cannot_write_until_it_is_accepted() {
    let root = std::env::temp_dir().join(format!("picbrncraft-config2-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let hex = root.join("config2.hex");
    // 16F887: CONFIG1 = 3FFF en 0x2007 y CONFIG2 = 3EFF (BOR4V = 0) en 0x2008.
    fs::write(&hex, ":04400E00FF3FFF3E33\n:00000001FF\n").unwrap();
    let run = |extra: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_PicBrnCraft"))
            .env("APPDATA", &root)
            .env("PICBRNCRAFT_LANG", "en")
            .current_dir(&root)
            .args(["cli", "program", "--sim", "--chip", "16F887", "--json"])
            .args(extra)
            .arg(&hex)
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();
        let result: Value = stdout.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).next_back().unwrap();
        (output.status.code(), result)
    };

    let (code, result) = run(&[]);
    assert_eq!(code, Some(1));
    assert_eq!(result["ok"], false);
    assert_eq!(result["needs_config2"], true);
    assert_eq!(result["config2"], "3EFF");

    let (code, result) = run(&["--accept-config2"]);
    assert_eq!(code, Some(0), "{result}");
    assert_eq!(result["ok"], true);

    fs::remove_dir_all(root).unwrap();
}
