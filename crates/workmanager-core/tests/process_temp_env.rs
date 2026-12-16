//! A13 返工：当前进程的 TEMP/TMP 必须指向便携 `data/temp`，并由后续子进程继承。
//!
//! WebView2 子进程由应用进程创建，继承创建时的进程环境；这里用同样的继承链路
//! （`cmd.exe`）证明子进程看到的是便携临时目录，而不是系统 TEMP。

mod support;

use std::env;
use std::process::Command;

use support::TestDir;

#[test]
fn process_temp_env_points_to_portable_temp_and_child_inherits() {
    let dir = TestDir::new("process-temp-env");
    let paths = dir.release_paths();

    assert!(paths.temp_dir.is_dir(), "data/temp 必须已创建");
    paths.apply_process_temp_environment();

    assert_eq!(
        env::var_os("TEMP"),
        Some(paths.temp_dir.clone().into_os_string())
    );
    assert_eq!(
        env::var_os("TMP"),
        Some(paths.temp_dir.clone().into_os_string())
    );

    let output = Command::new("cmd")
        .args(["/C", "echo %TEMP%&echo %TMP%"])
        .output()
        .expect("启动子进程读取继承的环境变量");
    assert!(output.status.success(), "子进程必须成功退出");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().map(str::trim).collect();
    let expected = paths.temp_dir.to_string_lossy();
    assert_eq!(
        lines,
        vec![expected.as_ref(), expected.as_ref()],
        "子进程必须继承便携 TEMP/TMP"
    );
}
