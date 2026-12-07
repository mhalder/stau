use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tempfile::TempDir;

/// Helper to get the path to the stau binary
fn stau_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_stau"))
}

/// Helper to create a test package with files
fn create_test_package(stau_dir: &std::path::Path, package_name: &str, files: &[&str]) {
    let package_dir = stau_dir.join(package_name);
    fs::create_dir_all(&package_dir).unwrap();

    for file_path in files {
        let full_path = package_dir.join(file_path);
        if let Some(parent) = full_path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        let mut file = File::create(&full_path).unwrap();
        writeln!(file, "test content for {}", file_path).unwrap();
    }
}

/// Helper to create an executable script
fn create_script(path: &std::path::Path, content: &str) {
    let mut file = File::create(path).unwrap();
    file.write_all(content.as_bytes()).unwrap();
    file.sync_all().unwrap();
    drop(file);

    let mut perms = fs::metadata(path).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(path, perms).unwrap();

    // Sync directory
    if let Some(parent) = path.parent()
        && let Ok(dir) = fs::File::open(parent)
    {
        let _ = dir.sync_all();
    }
}

#[test]
fn test_install_and_uninstall_workflow() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create a test package
    create_test_package(&stau_dir, "vim", &[".vimrc", ".vim/colors/theme.vim"]);

    // Install the package
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success(), "Install failed: {:?}", output);
    assert!(target_dir.join(".vimrc").exists());
    assert!(target_dir.join(".vim/colors/theme.vim").exists());
    assert!(target_dir.join(".vimrc").is_symlink());

    // Uninstall the package
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success(), "Uninstall failed: {:?}", output);
    assert!(target_dir.join(".vimrc").exists());
    assert!(!target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_install_with_setup_script() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with setup script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("setup-ran");
    let setup_script = package_dir.join("setup.sh");
    create_script(
        &setup_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install with setup script
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Install with setup failed: {:?}",
        output
    );
    assert!(marker_file.exists(), "Setup script didn't run");
    assert!(target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_install_setup_only_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let package_dir = stau_dir.join("betterwright");
    fs::create_dir(&package_dir).unwrap();

    let marker_file = target_dir.join("setup-ran");
    create_script(
        &package_dir.join("setup.sh"),
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "betterwright"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Setup-only package install failed: {:?}",
        output
    );
    assert!(marker_file.exists(), "Setup-only package script didn't run");
}

#[test]
fn test_install_no_setup_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("setup-ran");
    let setup_script = package_dir.join("setup.sh");
    create_script(
        &setup_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install with --no-setup
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(!marker_file.exists(), "Setup script ran when it shouldn't");
}

#[test]
fn test_list_command() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create multiple packages
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    // Install only vim
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // List packages
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let vim_row = stdout
        .lines()
        .find(|line| line.contains("vim"))
        .expect("vim row");
    assert!(vim_row.contains("ok"), "vim row: {vim_row}");
    let git_row = stdout
        .lines()
        .find(|line| line.contains("git"))
        .expect("git row");
    assert!(git_row.contains("missing"), "git row: {git_row}");
}

#[test]
fn test_adopt_command() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create a file in target directory
    let config_file = target_dir.join(".bashrc");
    fs::write(&config_file, "echo 'hello'").unwrap();

    // Adopt the file
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "bash", config_file.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "Adopt failed: {:?}", output);
    assert!(config_file.is_symlink(), "File should be a symlink");
    assert!(
        stau_dir.join("bash/.bashrc").exists(),
        "File should be in package"
    );
}

#[test]
fn test_status_command() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Status before install
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["status", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("not installed") || stdout.contains("Status for package"));
}

#[test]
fn test_dry_run_mode() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install with --dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(
        !target_dir.join(".vimrc").exists(),
        "Dry run should not create files"
    );
}

#[test]
fn test_conflict_detection() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Create conflicting file
    fs::write(target_dir.join(".vimrc"), "existing content").unwrap();

    // Try to install - should fail
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    assert!(!output.status.success(), "Should fail due to conflict");
    assert_eq!(output.status.code().unwrap(), 2, "Should exit with code 2");
}

#[test]
fn test_restow_command() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Restow
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Restow failed: stdout={:?}, stderr={:?}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_package_not_found_error() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Try to install non-existent package
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "nonexistent"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert_eq!(output.status.code().unwrap(), 1, "Should exit with code 1");
}

#[test]
fn test_clean_command() {
    use std::os::unix::fs as unix_fs;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc", ".vim/plugin.vim"]);

    // Install
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Manually break the .vimrc symlink by removing it and creating a broken one
    let target_vimrc = target_dir.join(".vimrc");
    fs::remove_file(&target_vimrc).unwrap();

    // Create a symlink pointing to a non-existent file
    let broken_target = stau_dir.join("vim/.nonexistent");
    unix_fs::symlink(&broken_target, &target_vimrc).unwrap();

    // Verify we have a broken symlink
    assert!(target_vimrc.symlink_metadata().is_ok());
    assert!(!target_vimrc.exists()); // Broken symlink

    // Clean the broken symlinks
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["clean", "vim"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Clean should succeed: stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Broken symlink should be removed
    assert!(
        target_vimrc.symlink_metadata().is_err(),
        "Broken symlink should be completely removed"
    );

    // Good symlink should still exist
    assert!(target_dir.join(".vim/plugin.vim").is_symlink());
}

#[test]
fn test_clean_no_broken_symlinks() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Clean when there are no broken symlinks
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["clean", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No broken symlinks"));
}

#[test]
fn test_uninstall_with_teardown_script() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with teardown script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("teardown-ran");
    let teardown_script = package_dir.join("teardown.sh");
    create_script(
        &teardown_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Uninstall with teardown script
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "vim"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Uninstall with teardown failed: {:?}",
        output
    );
    assert!(marker_file.exists(), "Teardown script didn't run");
}

#[test]
fn test_uninstall_no_teardown_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with teardown script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("teardown-ran");
    let teardown_script = package_dir.join("teardown.sh");
    create_script(
        &teardown_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Uninstall with --no-teardown
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "vim", "--no-teardown"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(
        !marker_file.exists(),
        "Teardown script ran when it shouldn't"
    );
}

#[test]
fn test_teardown_script_failure_continues() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with failing teardown script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let teardown_script = package_dir.join("teardown.sh");
    create_script(&teardown_script, "#!/bin/bash\nexit 1\n");

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Uninstall - should succeed despite teardown failure
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "vim"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Uninstall should succeed even if teardown fails"
    );

    // Verify uninstall still happened
    assert!(!target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_verbose_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install with --verbose
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--verbose"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Package directory:"));
    assert!(stdout.contains("Target directory:"));
    assert!(stdout.contains("STAU_DIR:"));
}

#[test]
fn test_adopt_multiple_files() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create files in target directory
    let bashrc = target_dir.join(".bashrc");
    let vimrc = target_dir.join(".vimrc");
    fs::write(&bashrc, "echo 'bash'").unwrap();
    fs::write(&vimrc, "echo 'vim'").unwrap();

    // Adopt multiple files
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args([
            "adopt",
            "shell",
            bashrc.to_str().unwrap(),
            vimrc.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert!(output.status.success(), "Adopt failed: {:?}", output);
    assert!(bashrc.is_symlink(), ".bashrc should be a symlink");
    assert!(vimrc.is_symlink(), ".vimrc should be a symlink");
    assert!(stau_dir.join("shell/.bashrc").exists());
    assert!(stau_dir.join("shell/.vimrc").exists());
}

#[test]
fn test_partial_install_status() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc", ".vim/plugin.vim"]);

    // Install the package
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Remove one symlink to create partial install
    fs::remove_file(target_dir.join(".vimrc")).unwrap();

    // List should show partial status
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("vim"));
    assert!(stdout.contains("1/2 links"), "stdout: {stdout}");
}

#[test]
fn test_install_empty_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create empty package directory
    let empty_pkg = stau_dir.join("empty");
    fs::create_dir(&empty_pkg).unwrap();

    // Install empty package
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "empty"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No files to link"));
}

#[test]
fn test_list_with_empty_stau_dir() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // List with no packages
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No packages found"));
}

#[test]
fn test_list_with_broken_symlinks() {
    use std::os::unix::fs as unix_fs;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc", ".vim/plugin.vim"]);

    // Install
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Break one symlink
    let target_vimrc = target_dir.join(".vimrc");
    fs::remove_file(&target_vimrc).unwrap();
    unix_fs::symlink(stau_dir.join("vim/.nonexistent"), &target_vimrc).unwrap();

    // List should show broken status
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("broken") || stdout.contains("BROKEN"));
}

#[test]
fn test_adopt_nonexistent_file() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let nonexistent = target_dir.join(".nonexistent");

    // Try to adopt nonexistent file
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "test", nonexistent.to_str().unwrap()])
        .output()
        .unwrap();

    // Should succeed but warn about the file
    assert!(output.status.success());
}

#[test]
fn test_adopt_file_outside_target() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let outside_file = temp_dir.path().join("outside.txt");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::write(&outside_file, "content").unwrap();

    // Try to adopt file outside target directory
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "test", outside_file.to_str().unwrap()])
        .output()
        .unwrap();

    // Should succeed but skip the file
    assert!(output.status.success());
}

#[test]
fn test_adopt_with_existing_file_in_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with existing file
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();
    fs::write(package_dir.join(".vimrc"), "existing").unwrap();

    // Create file in target
    let vimrc = target_dir.join(".vimrc");
    fs::write(&vimrc, "new").unwrap();

    // Try to adopt - should fail due to conflict
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "vim", vimrc.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert_eq!(output.status.code().unwrap(), 2); // ConflictingFile error
}

#[test]
fn test_clean_with_dry_run() {
    use std::os::unix::fs as unix_fs;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Create broken symlink
    let target_vimrc = target_dir.join(".vimrc");
    fs::remove_file(&target_vimrc).unwrap();
    unix_fs::symlink(stau_dir.join("vim/.nonexistent"), &target_vimrc).unwrap();

    // Clean with dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["clean", "vim", "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success());
    // Broken symlink should still exist
    assert!(target_vimrc.symlink_metadata().is_ok());
}

#[test]
fn test_restow_runs_setup_by_default() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with setup script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("setup-ran");
    let setup_script = package_dir.join("setup.sh");
    create_script(
        &setup_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first (without setup)
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Restow (setup runs by default now)
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(
        marker_file.exists(),
        "Setup script should have run by default"
    );
}

#[test]
fn test_restow_no_setup_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with setup script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("setup-ran");
    let setup_script = package_dir.join("setup.sh");
    create_script(
        &setup_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first (without setup)
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Restow with --no-setup
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim", "--no-setup"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(
        !marker_file.exists(),
        "Setup script should NOT have run with --no-setup"
    );
}

#[test]
fn test_restow_runs_teardown_by_default() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with teardown script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("teardown-ran");
    let teardown_script = package_dir.join("teardown.sh");
    create_script(
        &teardown_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first (without setup)
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Restow (teardown runs by default now)
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim", "--no-setup"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(
        marker_file.exists(),
        "Teardown script should have run by default"
    );
}

#[test]
fn test_restow_no_teardown_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with teardown script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("teardown-ran");
    let teardown_script = package_dir.join("teardown.sh");
    create_script(
        &teardown_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first (without setup)
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Restow with --no-teardown
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim", "--no-teardown", "--no-setup"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(
        !marker_file.exists(),
        "Teardown script should NOT have run with --no-teardown"
    );
}

#[test]
fn test_uninstall_empty_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create empty package
    let empty_pkg = stau_dir.join("empty");
    fs::create_dir(&empty_pkg).unwrap();

    // Uninstall empty package
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "empty"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No symlinks to remove"));
}

#[test]
fn test_status_with_conflict() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Create conflicting file (not a symlink)
    fs::write(target_dir.join(".vimrc"), "conflict").unwrap();

    // Status should show conflict
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["status", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[conflict]") || stdout.contains("not installed"));
}

#[test]
fn test_install_with_setup_script_failure() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with failing setup script
    let package_dir = stau_dir.join("vim");
    fs::create_dir(&package_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let setup_script = package_dir.join("setup.sh");
    create_script(&setup_script, "#!/bin/bash\nexit 1\n");

    // Install should fail
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert_eq!(output.status.code().unwrap(), 4); // SetupScriptFailed error
}

// Tests for --target CLI option
#[test]
fn test_install_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install using --target flag instead of env var
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args(["install", "vim", "--target", target_dir.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "Install with --target failed");
    assert!(target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_uninstall_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Uninstall using --target flag
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args(["uninstall", "vim", "--target", target_dir.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "Uninstall with --target failed");
    assert!(!target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_restow_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Restow using --target flag
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args(["restow", "vim", "--target", target_dir.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "Restow with --target failed");
    assert!(target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_adopt_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let config_file = target_dir.join(".bashrc");
    fs::write(&config_file, "echo 'hello'").unwrap();

    // Adopt using --target flag
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args([
            "adopt",
            "bash",
            config_file.to_str().unwrap(),
            "--target",
            target_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert!(output.status.success(), "Adopt with --target failed");
    assert!(config_file.is_symlink());
}

#[test]
fn test_list_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // List using --target flag
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args(["list", "--target", target_dir.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "List with --target failed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let vim_row = stdout
        .lines()
        .find(|line| line.contains("vim"))
        .expect("vim row");
    assert!(vim_row.contains("ok"), "vim row: {vim_row}");
}

#[test]
fn test_status_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Status using --target flag
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args(["status", "vim", "--target", target_dir.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "Status with --target failed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Status for package"));
}

#[test]
fn test_clean_with_target_flag() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Clean using --target flag
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .args(["clean", "vim", "--target", target_dir.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(output.status.success(), "Clean with --target failed");
}

// Tests for --verbose with other commands
#[test]
fn test_uninstall_verbose() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Uninstall with --verbose
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "vim", "--verbose"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Package directory:") || stdout.contains("Removing symlink:"));
}

#[test]
fn test_restow_verbose() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Restow with --verbose
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim", "--verbose"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Package directory:") || stdout.contains("Target directory:"));
}

#[test]
fn test_adopt_verbose() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let config_file = target_dir.join(".bashrc");
    fs::write(&config_file, "echo 'hello'").unwrap();

    // Adopt with --verbose
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "bash", config_file.to_str().unwrap(), "--verbose"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    // Verbose should show the file paths
    assert!(stdout.contains(".bashrc") || stdout.contains("bash"));
}

#[test]
fn test_clean_verbose() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Clean with --verbose
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["clean", "vim", "--verbose"])
        .output()
        .unwrap();

    assert!(output.status.success());
    // With verbose, should output something even if no broken symlinks
    assert!(!output.stdout.is_empty() || !output.stderr.is_empty());
}

// Tests for --dry-run with other commands
#[test]
fn test_uninstall_dry_run() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Uninstall with --dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "vim", "--dry-run"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Uninstall dry-run failed: stderr={:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Symlink should still exist (dry run doesn't actually uninstall)
    assert!(target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_restow_dry_run() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    // Restow with --dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["restow", "vim", "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success());
    // Symlink should still exist
    assert!(target_dir.join(".vimrc").is_symlink());
}

#[test]
fn test_adopt_dry_run() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let config_file = target_dir.join(".bashrc");
    fs::write(&config_file, "echo 'hello'").unwrap();

    // Adopt with --dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "bash", config_file.to_str().unwrap(), "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success());
    // File should not be a symlink (dry run doesn't actually adopt)
    assert!(!config_file.is_symlink());
    // Package directory should not be created
    assert!(!stau_dir.join("bash").exists());
}

// =============================================================================
// Tests for install --all
// =============================================================================

#[test]
fn test_install_all_packages() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create multiple packages
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);
    create_test_package(&stau_dir, "bash", &[".bashrc"]);

    // Install all packages
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Install --all failed: {:?}",
        output
    );

    // All packages should be installed
    assert!(target_dir.join(".vimrc").is_symlink());
    assert!(target_dir.join(".gitconfig").is_symlink());
    assert!(target_dir.join(".bashrc").is_symlink());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Installing 3 packages"));
    assert!(stdout.contains("Successfully installed all 3 packages"));
}

#[test]
fn test_install_all_with_empty_stau_dir() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Install --all with no packages
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No packages found"));
}

#[test]
fn test_install_all_with_no_setup() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create packages with setup scripts
    let vim_dir = stau_dir.join("vim");
    fs::create_dir(&vim_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("setup-ran");
    let setup_script = vim_dir.join("setup.sh");
    create_script(
        &setup_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install --all with --no-setup
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all", "--no-setup"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(target_dir.join(".vimrc").is_symlink());
    assert!(!marker_file.exists(), "Setup script should NOT have run");
}

#[test]
fn test_install_all_with_dry_run() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    // Install --all with --dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all", "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success());

    // No files should be created (dry run)
    assert!(!target_dir.join(".vimrc").exists());
    assert!(!target_dir.join(".gitconfig").exists());
}

#[test]
fn test_install_all_partial_failure() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create packages
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    // Create a conflict for vim
    fs::write(target_dir.join(".vimrc"), "existing content").unwrap();

    // Install --all should continue despite one failure
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    // Remaining packages are processed, but the command reports the failure
    assert_eq!(output.status.code(), Some(1));

    // git should be installed despite vim failure
    assert!(target_dir.join(".gitconfig").is_symlink());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("1 failed"));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Failed to install 1 of 2 packages"),
        "stderr: {stderr}"
    );
}

#[test]
fn test_install_all_and_package_mutual_exclusion() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Try to use both --all and a package name
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all", "vim"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Cannot specify both --all and a package name"));
}

#[test]
fn test_install_requires_package_or_all() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Try to install without package or --all
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Must specify either a package name or --all"));
}

// =============================================================================
// Tests for uninstall --all
// =============================================================================

#[test]
fn test_uninstall_all_packages() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create and install multiple packages
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);
    create_test_package(&stau_dir, "bash", &[".bashrc"]);

    // Install all first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    // Verify they're installed
    assert!(target_dir.join(".vimrc").is_symlink());
    assert!(target_dir.join(".gitconfig").is_symlink());
    assert!(target_dir.join(".bashrc").is_symlink());

    // Uninstall all packages
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "Uninstall --all failed: {:?}",
        output
    );

    // All files should be regular files now (not symlinks)
    assert!(!target_dir.join(".vimrc").is_symlink());
    assert!(!target_dir.join(".gitconfig").is_symlink());
    assert!(!target_dir.join(".bashrc").is_symlink());

    // Files should still exist (copied back)
    assert!(target_dir.join(".vimrc").exists());
    assert!(target_dir.join(".gitconfig").exists());
    assert!(target_dir.join(".bashrc").exists());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Uninstalling 3 packages"));
    assert!(stdout.contains("Successfully uninstalled all 3 packages"));
}

#[test]
fn test_uninstall_all_with_empty_stau_dir() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Uninstall --all with no packages
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No packages found"));
}

#[test]
fn test_uninstall_all_with_no_teardown() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create package with teardown script
    let vim_dir = stau_dir.join("vim");
    fs::create_dir(&vim_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("teardown-ran");
    let teardown_script = vim_dir.join("teardown.sh");
    create_script(
        &teardown_script,
        &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
    );

    // Install first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--no-setup"])
        .output()
        .unwrap();

    // Uninstall --all with --no-teardown
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all", "--no-teardown"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(!target_dir.join(".vimrc").is_symlink());
    assert!(!marker_file.exists(), "Teardown script should NOT have run");
}

#[test]
fn test_uninstall_all_with_dry_run() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    // Install all first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    // Uninstall --all with --dry-run
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all", "--dry-run"])
        .output()
        .unwrap();

    assert!(output.status.success());

    // Symlinks should still exist (dry run doesn't actually uninstall)
    assert!(target_dir.join(".vimrc").is_symlink());
    assert!(target_dir.join(".gitconfig").is_symlink());
}

#[test]
fn test_uninstall_all_partial_failure() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create packages
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);
    create_test_package(&stau_dir, "nonexistent_in_source", &[".config"]);

    // Install only vim and git
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "git"])
        .output()
        .unwrap();

    // Delete the source file for nonexistent_in_source to create a scenario where
    // uninstall will work but may encounter issues
    fs::remove_dir_all(stau_dir.join("nonexistent_in_source")).unwrap();
    fs::create_dir(stau_dir.join("nonexistent_in_source")).unwrap();

    // Uninstall --all should continue despite one having no symlinks
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all"])
        .output()
        .unwrap();

    // Command succeeds overall
    assert!(output.status.success());

    // vim and git should be uninstalled
    assert!(!target_dir.join(".vimrc").is_symlink());
    assert!(!target_dir.join(".gitconfig").is_symlink());
}

#[test]
fn test_uninstall_all_and_package_mutual_exclusion() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    // Try to use both --all and a package name
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all", "vim"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Cannot specify both --all and a package name"));
}

#[test]
fn test_uninstall_requires_package_or_all() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Try to uninstall without package or --all
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall"])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Must specify either a package name or --all"));
}

#[test]
fn test_uninstall_all_runs_teardown_scripts() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Create packages with teardown scripts
    let vim_dir = stau_dir.join("vim");
    fs::create_dir(&vim_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let git_dir = stau_dir.join("git");
    fs::create_dir(&git_dir).unwrap();
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    let vim_marker = target_dir.join("vim-teardown-ran");
    let git_marker = target_dir.join("git-teardown-ran");

    create_script(
        &vim_dir.join("teardown.sh"),
        &format!("#!/bin/bash\ntouch {}\n", vim_marker.display()),
    );
    create_script(
        &git_dir.join("teardown.sh"),
        &format!("#!/bin/bash\ntouch {}\n", git_marker.display()),
    );

    // Install all first (without setup)
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all", "--no-setup"])
        .output()
        .unwrap();

    // Uninstall --all (teardown should run by default)
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all"])
        .output()
        .unwrap();

    assert!(output.status.success());
    assert!(vim_marker.exists(), "Vim teardown script should have run");
    assert!(git_marker.exists(), "Git teardown script should have run");
}

#[test]
fn test_uninstall_all_verbose() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    // Install all first
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    // Uninstall --all with --verbose
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["uninstall", "--all", "--verbose"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);

    // Verbose output should show package-by-package progress
    assert!(stdout.contains("--- Uninstalling package:"));
    assert!(stdout.contains("Package directory:") || stdout.contains("STAU_DIR:"));
}

// =============================================================================
// Review regression tests
// =============================================================================

#[test]
fn test_install_with_relative_stau_dir_creates_valid_symlinks() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let output = Command::new(stau_binary())
        .current_dir(temp_dir.path())
        .env("STAU_DIR", "dotfiles")
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success(), "Install failed: {:?}", output);
    let link = target_dir.join(".vimrc");
    assert!(link.is_symlink());
    assert!(link.exists(), "Symlink must resolve to the package file");
    assert!(fs::read_link(&link).unwrap().is_absolute());
}

#[test]
fn test_package_name_outside_stau_dir_is_rejected() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(temp_dir.path(), "outside", &[".evilrc"]);

    for package in ["../outside", "/etc", "vim/nested", ".."] {
        let output = Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(["install", package])
            .output()
            .unwrap();

        assert_eq!(output.status.code(), Some(1), "package {package:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Invalid package name"), "stderr: {stderr}");
    }

    assert!(fs::read_dir(&target_dir).unwrap().next().is_none());
}

#[test]
fn test_install_conflict_creates_no_symlinks() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let files = [".a", ".b", ".c", ".d", ".e", ".f", ".config/x/y"];
    create_test_package(&stau_dir, "pkg", &files);
    fs::write(target_dir.join(".d"), "existing").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "pkg"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    for file in files {
        assert!(
            !target_dir.join(file).is_symlink(),
            "{file} must not be linked after a conflict"
        );
    }
    assert!(!target_dir.join(".config").exists());
}

#[test]
fn test_clean_removes_only_stale_package_symlinks() {
    use std::os::unix::fs as unix_fs;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(
        &stau_dir,
        "vim",
        &[
            ".vimrc",
            ".gvimrc",
            ".vim/colors/theme.vim",
            ".vim/plugin.vim",
        ],
    );

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "vim"]).status.success());

    // Files removed from the package leave stale stau symlinks behind
    fs::remove_file(stau_dir.join("vim/.gvimrc")).unwrap();
    fs::remove_file(stau_dir.join("vim/.vim/plugin.vim")).unwrap();

    // Broken symlinks owned by the user must never be touched
    fs::remove_file(target_dir.join(".vimrc")).unwrap();
    unix_fs::symlink("/nonexistent/user-link", target_dir.join(".vimrc")).unwrap();
    unix_fs::symlink("/nonexistent/other", target_dir.join(".other")).unwrap();

    let status = run(&["status", "vim"]);
    let stdout = String::from_utf8_lossy(&status.stdout);
    assert!(stdout.contains("2 broken"), "status: {stdout}");
    assert!(stdout.contains("[conflict]"), "status: {stdout}");

    let list = run(&["list"]);
    let stdout = String::from_utf8_lossy(&list.stdout);
    assert!(stdout.contains("2 broken"), "list: {stdout}");

    let clean = run(&["clean", "vim"]);
    assert!(clean.status.success(), "clean: {clean:?}");
    let stdout = String::from_utf8_lossy(&clean.stdout);
    assert!(
        stdout.contains("Cleaned 2 broken symlink(s)"),
        "clean: {stdout}"
    );

    assert!(target_dir.join(".gvimrc").symlink_metadata().is_err());
    assert!(
        target_dir
            .join(".vim/plugin.vim")
            .symlink_metadata()
            .is_err()
    );
    assert!(target_dir.join(".vimrc").is_symlink(), "user link removed");
    assert!(target_dir.join(".other").is_symlink(), "user link removed");
    assert!(target_dir.join(".vim/colors/theme.vim").is_symlink());
}

#[test]
fn test_adopt_relative_path() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::write(target_dir.join(".bashrc"), "echo 'hello'").unwrap();

    let output = Command::new(stau_binary())
        .current_dir(&target_dir)
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["adopt", "bash", ".bashrc"])
        .output()
        .unwrap();

    assert!(output.status.success(), "Adopt failed: {:?}", output);
    let link = target_dir.join(".bashrc");
    assert!(link.is_symlink(), "File should be a symlink");
    assert_eq!(fs::read_to_string(&link).unwrap(), "echo 'hello'");
    assert!(stau_dir.join("bash/.bashrc").is_file());
}

#[test]
fn test_adopt_skips_directories_and_symlinks() {
    use std::os::unix::fs as unix_fs;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir_all(target_dir.join(".config/app")).unwrap();
    fs::write(target_dir.join(".config/app/conf"), "x").unwrap();
    unix_fs::symlink("/etc/hostname", target_dir.join(".link")).unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args([
            "adopt",
            "app",
            target_dir.join(".config/app").to_str().unwrap(),
            target_dir.join(".link").to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert!(output.status.success(), "Adopt failed: {:?}", output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("No files adopted"), "stdout: {stdout}");
    assert!(stderr.contains("a directory"), "stderr: {stderr}");
    assert!(stderr.contains("a symlink"), "stderr: {stderr}");

    assert!(!target_dir.join(".config/app").is_symlink());
    assert!(target_dir.join(".config/app/conf").is_file());
    assert!(!stau_dir.join("app").exists());
}

#[test]
fn test_adopt_conflict_moves_nothing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(&stau_dir, "pkg", &[".b"]);
    fs::write(target_dir.join(".a"), "a").unwrap();
    fs::write(target_dir.join(".b"), "b").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args([
            "adopt",
            "pkg",
            target_dir.join(".a").to_str().unwrap(),
            target_dir.join(".b").to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(!target_dir.join(".a").is_symlink(), ".a must not be moved");
    assert_eq!(fs::read_to_string(target_dir.join(".a")).unwrap(), "a");
    assert!(!stau_dir.join("pkg/.a").exists());
}

#[test]
fn test_setup_script_can_read_stdin() {
    use std::process::Stdio;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let package_dir = stau_dir.join("pkg");
    fs::create_dir(&package_dir).unwrap();
    let answer_file = target_dir.join("answer");
    create_script(
        &package_dir.join("setup.sh"),
        &format!(
            "#!/bin/bash\nread -r answer\necho \"$answer\" > {}\necho 'script output'\n",
            answer_file.display()
        ),
    );

    let mut child = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "pkg"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"yes\n").unwrap();
    let output = child.wait_with_output().unwrap();

    assert!(output.status.success(), "Install failed: {:?}", output);
    assert_eq!(fs::read_to_string(&answer_file).unwrap().trim(), "yes");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("script output"), "stdout: {stdout}");
}

#[test]
fn test_dry_run_reports_scripts_without_verbose() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let marker_file = target_dir.join("script-ran");
    for script in ["setup.sh", "teardown.sh"] {
        create_script(
            &stau_dir.join("vim").join(script),
            &format!("#!/bin/bash\ntouch {}\n", marker_file.display()),
        );
    }

    for (command, script) in [("install", "setup.sh"), ("uninstall", "teardown.sh")] {
        let output = Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("XDG_STATE_HOME", temp_dir.path().join("state"))
            .env("STAU_TARGET", &target_dir)
            .args([command, "vim", "--dry-run"])
            .output()
            .unwrap();

        assert!(output.status.success(), "{command} failed: {:?}", output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            stdout.contains("Would execute:") && stdout.contains(script),
            "{command} stdout: {stdout}"
        );
    }

    assert!(!marker_file.exists(), "Dry run must not execute scripts");
}

#[test]
fn test_setup_script_with_missing_target_names_the_directory() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let missing_target = temp_dir.path().join("missing");

    fs::create_dir(&stau_dir).unwrap();
    let package_dir = stau_dir.join("pkg");
    fs::create_dir(&package_dir).unwrap();
    create_script(&package_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .args([
            "install",
            "pkg",
            "--target",
            missing_target.to_str().unwrap(),
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Invalid path"), "stderr: {stderr}");
    assert!(
        stderr.contains(missing_target.to_str().unwrap()),
        "stderr: {stderr}"
    );
    assert!(!stderr.contains("chmod"), "stderr: {stderr}");
}

#[test]
fn test_uninstall_continues_after_a_failed_file() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(&stau_dir, "pkg", &[".a", "locked/.b", ".c"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&["install", "pkg"]).status.success());

    // Removing locked/.b fails once its directory is read-only
    let locked = target_dir.join("locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
    if fs::write(locked.join("probe"), "").is_ok() {
        // Running as root, where permissions are not enforced
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }

    let output = run(&["uninstall", "pkg"]);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(output.status.code(), Some(3), "output: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("locked/.b"), "stderr: {stderr}");

    for file in [".a", ".c"] {
        let path = target_dir.join(file);
        assert!(!path.is_symlink(), "{file} should be uninstalled");
        assert!(path.is_file(), "{file} should be copied back");
    }
    assert!(locked.join(".b").is_symlink());
}

#[test]
fn test_uninstall_restores_symlink_when_copy_back_fails() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(&stau_dir, "pkg", &[".a", ".secret"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&["install", "pkg"]).status.success());

    // Copying .secret back fails once the package file is unreadable
    let secret = stau_dir.join("pkg/.secret");
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&secret).is_ok() {
        // Running as root, where permissions are not enforced
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }

    let output = run(&["uninstall", "pkg"]);
    fs::set_permissions(&secret, fs::Permissions::from_mode(0o644)).unwrap();

    assert_eq!(output.status.code(), Some(3), "output: {output:?}");
    assert!(
        target_dir.join(".secret").is_symlink(),
        "symlink must be restored when the copy fails"
    );
    assert!(!target_dir.join(".a").is_symlink());
    assert!(target_dir.join(".a").is_file());
}

#[test]
fn test_clean_deep_finds_links_below_removed_directories() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    create_test_package(&stau_dir, "app", &[".apprc", ".config/app/old/settings"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&["install", "app"]).status.success());

    // Remove a whole directory from the package after installing it
    fs::remove_dir_all(stau_dir.join("app/.config")).unwrap();
    let stale = target_dir.join(".config/app/old/settings");

    let plain = run(&["clean", "app"]);
    assert!(plain.status.success(), "clean: {plain:?}");
    assert!(stale.is_symlink(), "plain clean does not scan removed dirs");

    let dry_run = run(&["clean", "app", "--deep", "--dry-run"]);
    assert!(dry_run.status.success(), "clean --deep -n: {dry_run:?}");
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains(stale.to_str().unwrap()), "stdout: {stdout}");
    assert!(stale.is_symlink(), "dry run must not remove the link");

    let deep = run(&["clean", "app", "--deep"]);
    assert!(deep.status.success(), "clean --deep: {deep:?}");
    assert!(stale.symlink_metadata().is_err(), "stale link removed");
    assert!(target_dir.join(".apprc").is_symlink());
}

// =============================================================================
// Tests for automation CLI features (multi-package, profiles, JSON, verify,
// non-interactive/timeout/env script options)
// =============================================================================

#[test]
fn test_install_multiple_packages_in_given_order() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let marker = target_dir.join("order.txt");
    for pkg in ["zebra", "alpha", "mike"] {
        let pkg_dir = stau_dir.join(pkg);
        fs::create_dir_all(&pkg_dir).unwrap();
        create_script(
            &pkg_dir.join("setup.sh"),
            &format!("#!/bin/bash\necho {pkg} >> {}\n", marker.display()),
        );
    }

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "mike", "zebra", "alpha"])
        .output()
        .unwrap();

    assert!(output.status.success(), "install failed: {output:?}");
    let contents = fs::read_to_string(&marker).unwrap();
    let order: Vec<&str> = contents.lines().collect();
    assert_eq!(order, vec!["mike", "zebra", "alpha"]);
}

#[test]
fn test_install_all_is_alphabetical() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let marker = target_dir.join("order.txt");
    for pkg in ["zebra", "alpha", "mike"] {
        let pkg_dir = stau_dir.join(pkg);
        fs::create_dir_all(&pkg_dir).unwrap();
        create_script(
            &pkg_dir.join("setup.sh"),
            &format!("#!/bin/bash\necho {pkg} >> {}\n", marker.display()),
        );
    }

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all"])
        .output()
        .unwrap();

    assert!(output.status.success(), "install --all failed: {output:?}");
    let contents = fs::read_to_string(&marker).unwrap();
    let order: Vec<&str> = contents.lines().collect();
    assert_eq!(order, vec!["alpha", "mike", "zebra"]);
}

#[test]
fn test_install_profile_preserves_order() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let marker = target_dir.join("order.txt");
    for pkg in ["mise", "sesh", "git"] {
        let pkg_dir = stau_dir.join(pkg);
        fs::create_dir_all(&pkg_dir).unwrap();
        create_script(
            &pkg_dir.join("setup.sh"),
            &format!("#!/bin/bash\necho {pkg} >> {}\n", marker.display()),
        );
    }

    let profiles_dir = stau_dir.join("profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(
        profiles_dir.join("headless"),
        "# ordering matters\n\nmise\nsesh\n\ngit\n",
    )
    .unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--profile", "headless"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "install --profile failed: {output:?}"
    );
    let contents = fs::read_to_string(&marker).unwrap();
    let order: Vec<&str> = contents.lines().collect();
    assert_eq!(order, vec!["mise", "sesh", "git"]);
}

#[test]
fn test_profiles_directory_is_not_a_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let profiles_dir = stau_dir.join("profiles");
    fs::create_dir_all(&profiles_dir).unwrap();
    fs::write(profiles_dir.join("headless"), "vim\n").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("vim"));
    assert!(!stdout.contains("profiles"), "stdout: {stdout}");
}

#[test]
fn test_status_json() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["status", "--json", "vim"])
        .output()
        .unwrap();

    assert!(output.status.success(), "status --json failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");

    assert_eq!(value["stau_dir"], stau_dir.display().to_string());
    assert_eq!(value["target"], target_dir.display().to_string());

    let package = &value["packages"][0];
    assert_eq!(package["name"], "vim");
    assert_eq!(package["state"], "installed");
    assert_eq!(package["setup_script"], true);
    assert_eq!(package["teardown_script"], false);
    assert_eq!(package["counts"]["installed"], 1);
    assert_eq!(package["counts"]["not_installed"], 0);
    assert_eq!(package["counts"]["conflict"], 0);
    assert_eq!(package["counts"]["broken"], 0);

    let file = &package["files"][0];
    assert_eq!(file["rel"], ".vimrc");
    assert_eq!(file["state"], "installed");
    assert_eq!(
        file["target"],
        target_dir.join(".vimrc").display().to_string()
    );
}

#[test]
fn test_status_json_restored_after_uninstall() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "vim"]).status.success());
    assert!(run(&["uninstall", "vim"]).status.success());

    let output = run(&["status", "--json", "vim"]);
    assert!(output.status.success(), "status --json failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");

    let package = &value["packages"][0];
    assert_eq!(package["state"], "not_installed");
    assert_eq!(package["files"][0]["state"], "restored");
}

#[test]
fn test_status_json_hook_only_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // No files at all, only a setup hook: nothing to link, so the package state
    // must say that rather than claim it is not installed.
    let pkg_dir = stau_dir.join("hookonly");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["status", "--json", "hookonly"])
        .output()
        .unwrap();

    assert!(output.status.success(), "status --json failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");

    let package = &value["packages"][0];
    assert_eq!(package["name"], "hookonly");
    assert_eq!(package["state"], "hook_only");
    assert_eq!(package["setup_script"], true);
    assert_eq!(package["teardown_script"], false);
    assert_eq!(package["counts"]["installed"], 0);
    assert_eq!(package["files"].as_array().unwrap().len(), 0);
}

#[test]
fn test_list_hook_only_package() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("hookonly");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success(), "list failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let row = stdout
        .lines()
        .find(|line| line.contains("hookonly"))
        .expect("hookonly row");
    assert!(row.contains("hook"), "hookonly row: {row}");
    assert!(row.contains("setup"), "hookonly row: {row}");
}

#[test]
fn test_list_long_shows_link_counts() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc", ".gvimrc"]);
    let _ = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim"])
        .output()
        .unwrap();

    let plain = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();
    let plain = String::from_utf8_lossy(&plain.stdout);
    assert!(
        !plain.contains("2 links"),
        "default list should stay quiet: {plain}"
    );

    let long = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list", "--long"])
        .output()
        .unwrap();
    assert!(long.status.success(), "list --long failed: {long:?}");
    let long = String::from_utf8_lossy(&long.stdout);
    assert!(long.contains("2 links"), "list --long: {long}");
}

#[test]
fn test_list_reports_conflict_state() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    // A regular file at the target path is a conflict: stau will not overwrite it.
    fs::write(target_dir.join(".vimrc"), "not managed by stau\n").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["list"])
        .output()
        .unwrap();

    assert!(output.status.success(), "list failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let row = stdout
        .lines()
        .find(|line| line.contains("vim"))
        .expect("vim row");
    assert!(row.contains("conflict"), "vim row: {row}");
    assert!(stdout.contains("1 conflict"), "summary: {stdout}");
}

#[test]
fn test_verify_installed_and_uninstalled() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    // Not installed yet: verify installed fails with 5
    let output = run(&["verify", "--expect", "installed", "vim"]);
    assert_eq!(output.status.code(), Some(5), "output: {output:?}");

    assert!(run(&["install", "vim"]).status.success());

    // Installed: verify installed passes
    assert!(
        run(&["verify", "--expect", "installed", "vim"])
            .status
            .success()
    );
    // ...but verify uninstalled fails with 5
    assert_eq!(
        run(&["verify", "--expect", "uninstalled", "vim"])
            .status
            .code(),
        Some(5)
    );

    assert!(run(&["uninstall", "vim"]).status.success());

    // Copy-back contract: verify uninstalled passes, verify installed fails
    assert!(
        run(&["verify", "--expect", "uninstalled", "vim"])
            .status
            .success()
    );
    assert_eq!(
        run(&["verify", "--expect", "installed", "vim"])
            .status
            .code(),
        Some(5)
    );
}

#[test]
fn test_verify_json() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["verify", "--json", "vim"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(5), "output: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(value["ok"], false);
    assert_eq!(value["packages"][0]["name"], "vim");
    assert_eq!(value["packages"][0]["ok"], false);
    assert_eq!(value["packages"][0]["mismatches"][0]["rel"], ".vimrc");
    assert_eq!(
        value["packages"][0]["mismatches"][0]["expected"],
        "installed"
    );
    assert_eq!(
        value["packages"][0]["mismatches"][0]["actual"],
        "not_installed"
    );
}

#[test]
fn test_verify_package_not_found() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["verify", "nonexistent"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "output: {output:?}");
}

#[test]
fn test_non_interactive_script_stdin_is_null() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("pkg");
    fs::create_dir_all(&pkg_dir).unwrap();
    let got = target_dir.join("got");
    let eof = target_dir.join("eof");
    create_script(
        &pkg_dir.join("setup.sh"),
        &format!(
            "#!/bin/bash\nif read -r line; then echo \"got:$line\" > {}; else touch {}; fi\n",
            got.display(),
            eof.display()
        ),
    );

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "pkg", "--non-interactive"])
        .output()
        .unwrap();

    assert!(output.status.success(), "install failed: {output:?}");
    assert!(eof.exists(), "read should hit EOF with /dev/null stdin");
    assert!(!got.exists());
}

#[test]
fn test_script_timeout() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("pkg");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\nsleep 30\n");

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "pkg", "--script-timeout", "100ms"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(4), "output: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("timed out"), "stderr: {stderr}");
}

#[test]
fn test_set_env_passed_to_script() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("pkg");
    fs::create_dir_all(&pkg_dir).unwrap();
    let out = target_dir.join("env.txt");
    create_script(
        &pkg_dir.join("setup.sh"),
        &format!("#!/bin/bash\necho \"$MY_VAR\" > {}\n", out.display()),
    );

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "pkg", "--set", "MY_VAR=hello"])
        .output()
        .unwrap();

    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(fs::read_to_string(&out).unwrap().trim(), "hello");
}

#[test]
fn test_restow_all() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "--all"]).status.success());
    let output = run(&["restow", "--all"]);
    assert!(output.status.success(), "restow --all failed: {output:?}");
    assert!(target_dir.join(".vimrc").is_symlink());
    assert!(target_dir.join(".gitconfig").is_symlink());
}

#[test]
fn test_install_all_json_summary() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all", "--json"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "install --all --json failed: {output:?}"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(value["ok"], true);
    assert_eq!(value["packages"].as_array().unwrap().len(), 2);
}

#[test]
fn test_install_json_summary_reports_failures() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);
    fs::write(target_dir.join(".vimrc"), "conflict").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--all", "--json"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "output: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(value["ok"], false);
    let packages = value["packages"].as_array().unwrap();
    let failed = packages
        .iter()
        .find(|p| p["ok"] == false)
        .expect("one package failed");
    assert_eq!(failed["name"], "vim");
    assert!(failed["error"].as_str().unwrap().contains("Conflicting"));
}

// =============================================================================
// Fix-round regression tests (cross-review findings)
// =============================================================================

#[test]
fn test_install_json_stdout_pure_with_printing_hook() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("noisy");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_script(
        &pkg_dir.join("setup.sh"),
        "#!/bin/bash\necho hello-from-hook\n",
    );

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "noisy", "--json"])
        .output()
        .unwrap();

    assert!(output.status.success(), "install failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout must be one JSON object");
    assert_eq!(value["ok"], true);
    assert_eq!(value["packages"][0]["name"], "noisy");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("hello-from-hook"),
        "hook output should be redirected to stderr: {stderr}"
    );
    assert!(!stdout.contains("hello-from-hook"));
}

#[test]
fn test_uninstall_json_reports_teardown_failure() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("pkg");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "pkg", &[".rc"]);
    create_script(&pkg_dir.join("teardown.sh"), "#!/bin/bash\nexit 1\n");

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "pkg"]).status.success());

    let output = run(&["uninstall", "pkg", "--json"]);
    assert_eq!(output.status.code(), Some(1), "output: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(value["ok"], false);
    assert_eq!(value["packages"][0]["ok"], false);
    assert_eq!(value["packages"][0]["teardown_failed"], true);
}

#[test]
fn test_verify_ignores_stale_removed_file() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "pkg", &[".a", ".b"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "pkg"]).status.success());
    assert!(target_dir.join(".a").is_symlink());
    assert!(target_dir.join(".b").is_symlink());

    // Remove .b from the package, leaving a stale broken link at ~/.b. verify
    // is scoped to the files still present in the package, so it must not fail.
    fs::remove_file(stau_dir.join("pkg/.b")).unwrap();

    let output = run(&["verify", "--expect", "installed", "pkg"]);
    assert!(
        output.status.success(),
        "verify must ignore a stale link to a removed file: {output:?}"
    );
}

#[test]
fn test_status_json_unreadable_file_is_conflict() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "pkg", &[".x"]);

    // A mode-000 regular file at the target is unreadable for a non-root user.
    fs::write(target_dir.join(".x"), "existing").unwrap();
    fs::set_permissions(target_dir.join(".x"), fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(target_dir.join(".x")).is_ok() {
        // Running as root, where permissions are not enforced.
        fs::set_permissions(target_dir.join(".x"), fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    // status --json reports the unreadable file as a conflict instead of
    // aborting the whole envelope with an I/O error.
    let output = run(&["status", "--json", "pkg"]);
    assert!(output.status.success(), "status --json failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(value["packages"][0]["files"][0]["state"], "conflict");
    assert_eq!(value["packages"][0]["counts"]["conflict"], 1);

    // verify keeps the I/O exit code for the same unreadable file.
    let output = run(&["verify", "--expect", "installed", "pkg"]);
    assert_eq!(output.status.code(), Some(3), "output: {output:?}");
}

#[test]
fn test_status_multiple_packages_without_json() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_test_package(&stau_dir, "git", &[".gitconfig"]);

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["status", "vim", "git"])
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Status for package 'vim'"),
        "stdout: {stdout}"
    );
    assert!(
        stdout.contains("Status for package 'git'"),
        "stdout: {stdout}"
    );
}

#[test]
fn test_install_json_reports_exit_code_and_kind() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    fs::write(target_dir.join(".vimrc"), "existing").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "vim", "--json"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "output: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let package = &value["packages"][0];
    assert_eq!(package["ok"], false);
    assert_eq!(package["exit_code"], 2);
    assert_eq!(package["error_kind"], "conflict");
}

#[test]
fn test_install_duplicate_package_runs_hook_once() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("hookonly");
    fs::create_dir_all(&pkg_dir).unwrap();
    let marker = target_dir.join("runs.txt");
    create_script(
        &pkg_dir.join("setup.sh"),
        &format!("#!/bin/bash\necho ran >> {}\n", marker.display()),
    );

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .env("STAU_TARGET", &target_dir)
        .args(["install", "hookonly", "hookonly"])
        .output()
        .unwrap();

    assert!(output.status.success(), "install failed: {output:?}");
    let runs = fs::read_to_string(&marker).unwrap().lines().count();
    assert_eq!(
        runs, 1,
        "duplicate package must run its hook once, got {runs}"
    );
}

#[test]
fn test_install_missing_profile_exits_1() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["install", "--profile", "nope"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "output: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Profile not found"), "stderr: {stderr}");
}

#[test]
fn test_set_rejects_stau_own_variables() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "pkg", &[".rc"]);

    for var in ["STAU_DIR", "STAU_TARGET", "STAU_PACKAGE"] {
        let output = Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(["install", "pkg", "--set", &format!("{var}=x")])
            .output()
            .unwrap();

        assert_eq!(output.status.code(), Some(1), "var {var}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("cannot override"), "stderr: {stderr}");
    }
}

#[test]
fn test_completion_works_without_a_stau_dir() {
    let temp_dir = TempDir::new().unwrap();
    let missing = temp_dir.path().join("does-not-exist");

    for (shell, needle) in [("zsh", "#compdef stau"), ("fish", "complete -c stau")] {
        let output = Command::new(stau_binary())
            .env("STAU_DIR", &missing)
            .args(["completion", shell])
            .output()
            .unwrap();

        assert!(output.status.success(), "{shell} failed: {output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains(needle), "{shell} script: {stdout}");
        assert!(stdout.contains("install"), "{shell} script: {stdout}");
    }
}

#[test]
fn test_completion_rejects_unknown_shell() {
    let output = Command::new(stau_binary())
        .args(["completion", "nushell"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2), "output: {output:?}");
}

#[test]
fn test_closed_pipe_exits_by_signal_without_panicking() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    // Enough files that the output cannot fit in the 64 KiB pipe buffer, so
    // the write hits the closed read end even if the reader closes late.
    let files: Vec<String> = (0..2000).map(|i| format!(".conf{i}")).collect();
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    create_test_package(&stau_dir, "big", &files);

    let mut child = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .args(["status", "big"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // Close the read end, the way `| head -1` does after its first lines.
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("panicked"), "stderr: {stderr}");
    assert_eq!(output.status.code(), None, "stderr: {stderr}");
    assert_eq!(output.status.signal(), Some(13), "expected SIGPIPE");
}

// =============================================================================
// Template rendering tests
// =============================================================================

#[test]
fn test_template_install_status_drift_restow_uninstall() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");

    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let pkg_dir = stau_dir.join("git");
    fs::create_dir_all(pkg_dir.join(".local/bin")).unwrap();
    fs::write(
        pkg_dir.join(".gitconfig.tmpl"),
        "email = {{ user.email }}\n",
    )
    .unwrap();
    let hello_tmpl = pkg_dir.join(".local/bin/hello.tmpl");
    fs::write(&hello_tmpl, "#!/bin/sh\necho {{ stau.hostname }}\n").unwrap();
    let mut perms = fs::metadata(&hello_tmpl).unwrap().permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&hello_tmpl, perms).unwrap();

    // `--set` is ephemeral, so every command in the workflow re-supplies it
    // (machine-specific values belong in machine.toml; --set overrides them).
    let run = |args: &[&str]| {
        let mut full = args.to_vec();
        full.extend_from_slice(&["--set", "user.email=me@example.com"]);
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(&full)
            .output()
            .unwrap()
    };

    // Install, rendering .gitconfig from --set and preserving the exec bit.
    let output = run(&["install", "git"]);
    assert!(output.status.success(), "install failed: {output:?}");

    let gitconfig = target_dir.join(".gitconfig");
    let hello = target_dir.join(".local/bin/hello");
    assert!(
        gitconfig.is_file(),
        "rendered target must be a regular file"
    );
    assert!(!gitconfig.is_symlink());
    assert_eq!(
        fs::read_to_string(&gitconfig).unwrap(),
        "email = me@example.com\n"
    );
    let mode = fs::metadata(&hello).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111, "exec bit must be preserved");

    // status --json shows installed with no drift.
    let output = run(&["status", "--json", "git"]);
    assert!(output.status.success(), "status --json failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["state"], "installed");
    assert_eq!(value["packages"][0]["files"][0]["state"], "installed");
    assert_eq!(value["packages"][0]["counts"]["drift"], 0);

    // Editing the target makes it drift.
    fs::write(&gitconfig, "email = changed\n").unwrap();
    let output = run(&["status", "git"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[drift]"), "status stdout: {stdout}");

    let output = run(&["status", "--json", "git"]);
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["counts"]["drift"], 1);
    assert_eq!(value["packages"][0]["files"][0]["state"], "drift");

    // restow re-renders the changed template.
    let output = run(&["restow", "git"]);
    assert!(output.status.success(), "restow failed: {output:?}");
    assert_eq!(
        fs::read_to_string(&gitconfig).unwrap(),
        "email = me@example.com\n"
    );

    // Uninstall discards local edits with a warning and never copies the
    // template back: the rendered target is simply removed.
    fs::write(&gitconfig, "locally modified\n").unwrap();
    let output = run(&["uninstall", "git"]);
    assert!(output.status.success(), "uninstall failed: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("discarding local modifications"),
        "uninstall stderr: {stderr}"
    );
    assert!(!gitconfig.exists(), "rendered target must be removed");
    assert!(!hello.exists());
    assert!(
        pkg_dir.join(".gitconfig.tmpl").is_file(),
        "the template source is untouched"
    );
}

#[test]
fn test_install_refresh_rendered_rewrites_drift() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nname = \"Alice\"\n").unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "demo"]).status.success());
    let target = target_dir.join(".config/app/conf");
    assert_eq!(fs::read_to_string(&target).unwrap(), "x = Alice\n");

    // Drift the rendered target: the default install still conflicts, and the
    // opt-in flag re-renders it in place.
    fs::write(&target, "x = changed\n").unwrap();
    let output = run(&["install", "demo"]);
    assert_eq!(
        output.status.code(),
        Some(2),
        "plain install must conflict: {output:?}"
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "x = changed\n");

    let output = run(&["install", "demo", "--refresh-rendered"]);
    assert!(output.status.success(), "refresh failed: {output:?}");
    assert_eq!(fs::read_to_string(&target).unwrap(), "x = Alice\n");
}

#[test]
fn test_install_refresh_rendered_still_conflicts_on_symlink() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nname = \"Alice\"\n").unwrap();

    let pkg = stau_dir.join("pkg");
    fs::create_dir_all(pkg.join(".config/app")).unwrap();
    fs::write(pkg.join(".config/app/conf.tmpl"), "x = {{ user.name }}\n").unwrap();
    fs::write(pkg.join(".rc"), "content\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "pkg"]).status.success());
    let conf = target_dir.join(".config/app/conf");
    let rc = target_dir.join(".rc");
    assert_eq!(fs::read_to_string(&conf).unwrap(), "x = Alice\n");
    assert!(rc.is_symlink());

    // Drift the rendered target and turn the symlink into a conflicting file.
    fs::write(&conf, "x = drifted\n").unwrap();
    fs::remove_file(&rc).unwrap();
    fs::write(&rc, "conflict\n").unwrap();

    let output = run(&["install", "pkg", "--refresh-rendered"]);
    assert_eq!(output.status.code(), Some(2), "output: {output:?}");
    // The symlink conflict aborts the package before any render is refreshed.
    assert_eq!(fs::read_to_string(&conf).unwrap(), "x = drifted\n");
}

#[test]
fn test_install_refresh_rendered_dry_run_writes_nothing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nname = \"Alice\"\n").unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "demo"]).status.success());
    let target = target_dir.join(".config/app/conf");
    fs::write(&target, "x = changed\n").unwrap();

    let output = run(&["install", "demo", "--refresh-rendered", "--dry-run"]);
    assert!(output.status.success(), "dry-run failed: {output:?}");
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "x = changed\n",
        "dry-run must leave the target untouched"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("(would refresh)"), "stdout: {stdout}");
}

#[test]
fn test_install_json_reports_rendered_refreshed() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nname = \"Alice\"\n").unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    // A fresh install reports the field, present even when nothing refreshed.
    let output = run(&["install", "demo", "--json"]);
    assert!(output.status.success(), "install --json failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["rendered_refreshed"], 0);

    // Drift and refresh: the field reports the refreshed count.
    let target = target_dir.join(".config/app/conf");
    fs::write(&target, "x = changed\n").unwrap();
    let output = run(&["install", "demo", "--refresh-rendered", "--json"]);
    assert!(output.status.success(), "refresh --json failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["rendered_refreshed"], 1);
}

#[test]
fn test_install_refresh_rendered_broken_template_exits_6() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ missing.var }}\n").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args(["install", "demo", "--refresh-rendered"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(6), "output: {output:?}");
}

#[test]
fn test_install_refresh_rendered_human_summary_counts() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nname = \"Alice\"\n").unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    // A plain install reports no refreshed clause.
    let output = run(&["install", "demo"]);
    assert!(output.status.success(), "install failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("refreshed"), "stdout: {stdout}");

    // Drift the one target; refreshing reports the count.
    let target = target_dir.join(".config/app/conf");
    fs::write(&target, "x = changed\n").unwrap();
    let output = run(&["install", "demo", "--refresh-rendered"]);
    assert!(output.status.success(), "refresh failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(", 1 refreshed"), "stdout: {stdout}");
}

#[test]
fn test_install_refresh_rendered_json_counts_two_targets() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nname = \"Alice\"\n").unwrap();

    let pkg = stau_dir.join("pkg");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("a.tmpl"), "{{ user.name }}\n").unwrap();
    fs::write(pkg.join("b.tmpl"), "{{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "pkg"]).status.success());
    fs::write(target_dir.join("a"), "changed\n").unwrap();
    fs::write(target_dir.join("b"), "changed\n").unwrap();

    let output = run(&["install", "pkg", "--refresh-rendered", "--json"]);
    assert!(output.status.success(), "refresh --json failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["rendered_refreshed"], 2);
}

#[test]
fn test_install_refresh_rendered_directory_conflict_exits_2() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let pkg = stau_dir.join("pkg");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("foo.tmpl"), "x\n").unwrap();

    // A directory sits where the rendered target belongs.
    fs::create_dir(target_dir.join("foo")).unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args(["install", "pkg", "--refresh-rendered"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2), "output: {output:?}");
}

#[test]
fn test_uninstall_and_restow_json_omit_rendered_refreshed() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "vim"]).status.success());

    let output = run(&["restow", "vim", "--json"]);
    assert!(output.status.success(), "restow --json failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert!(value["packages"][0].get("rendered_refreshed").is_none());

    let output = run(&["uninstall", "vim", "--json"]);
    assert!(
        output.status.success(),
        "uninstall --json failed: {output:?}"
    );
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert!(value["packages"][0].get("rendered_refreshed").is_none());
}

#[test]
fn test_install_json_reports_rendered_refreshed_on_failure() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    // Case A: an early conflict (a directory at the render target) reports 0.
    fs::create_dir_all(stau_dir.join("conflict")).unwrap();
    fs::write(stau_dir.join("conflict/foo.tmpl"), "x\n").unwrap();
    fs::create_dir(target_dir.join("foo")).unwrap();

    let output = run(&["install", "conflict", "--refresh-rendered", "--json"]);
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    let entry = &value["packages"][0];
    assert_eq!(entry["error_kind"], "conflict");
    assert_eq!(entry["exit_code"], 2);
    assert_eq!(entry["rendered_refreshed"], 0);

    // Case B: a setup failure after one refresh reports the partial count.
    let pkg = stau_dir.join("setupfail");
    fs::create_dir_all(&pkg).unwrap();
    fs::write(pkg.join("conf.tmpl"), "fresh = true\n").unwrap();
    create_script(&pkg.join("setup.sh"), "#!/bin/bash\nexit 1\n");

    assert!(
        run(&["install", "setupfail", "--no-setup"])
            .status
            .success()
    );
    let target = target_dir.join("conf");
    assert_eq!(fs::read_to_string(&target).unwrap(), "fresh = true\n");

    fs::write(&target, "drifted\n").unwrap();
    let output = run(&["install", "setupfail", "--refresh-rendered", "--json"]);
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    let entry = &value["packages"][0];
    assert_eq!(entry["rendered_refreshed"], 1);
    assert_eq!(entry["exit_code"], 4);
    // The drift was refreshed before the setup failure.
    assert_eq!(fs::read_to_string(&target).unwrap(), "fresh = true\n");
}

#[test]
fn test_data_command_toml_and_json() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    let out = run(&["data", "--set", "host.pgx=10.0.0.1"]);
    assert!(out.status.success(), "data failed: {out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("[stau]") || stdout.contains("stau"),
        "stdout: {stdout}"
    );
    assert!(stdout.contains("10.0.0.1"), "stdout: {stdout}");

    let out = run(&["data", "--json", "--set", "host.pgx=10.0.0.1"]);
    assert!(out.status.success(), "data --json failed: {out:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&out.stdout)).expect("valid JSON");
    assert_eq!(value["host"]["pgx"], "10.0.0.1");
    assert!(value["stau"].is_object());
}

#[test]
fn test_data_set_writes_machine_toml() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();

    let machine = xdg.join("stau/machine.toml");
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args(["data", "set", "host.pgx", "10.0.0.1"])
        .output()
        .unwrap();

    assert!(output.status.success(), "data set failed: {output:?}");
    let contents = fs::read_to_string(&machine).unwrap();
    assert!(contents.contains("pgx"), "machine.toml: {contents}");

    // A second call with a TOML literal types it as an integer.
    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args(["data", "set", "host.port", "22"])
        .output()
        .unwrap();
    assert!(output.status.success(), "data set failed: {output:?}");
    let contents = fs::read_to_string(&machine).unwrap();
    assert!(contents.contains("22"), "machine.toml: {contents}");
}

#[test]
fn test_render_command() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&xdg).unwrap();
    fs::write(stau_dir.join("greet.tmpl"), "hi {{ user.name }}").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args(["render", "greet.tmpl", "--set", "user.name=alice"])
        .output()
        .unwrap();

    assert!(output.status.success(), "render failed: {output:?}");
    // Render prints the exact result with no added newline.
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hi alice");
}

#[test]
fn test_uninstall_removes_target_when_template_breaks() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir_all(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(
        run(&["install", "demo", "--set", "user.name=Alice"])
            .status
            .success()
    );
    let target = target_dir.join(".config/app/conf");
    assert!(target.is_file());

    // Break the template after install: uninstall must still remove the target.
    fs::write(&conf, "x = {{ missing.var }}\n").unwrap();

    let output = run(&["uninstall", "demo"]);
    assert!(output.status.success(), "uninstall: {output:?}");
    assert!(!target.exists(), "rendered target must be removed");
}

#[test]
fn test_restow_with_broken_template_fails_without_removing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir_all(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(
        run(&["install", "demo", "--set", "user.name=Alice"])
            .status
            .success()
    );
    let target = target_dir.join(".config/app/conf");
    let original = fs::read_to_string(&target).unwrap();

    // A broken template must fail the restow before anything is removed.
    fs::write(&conf, "x = {{ missing.var }}\n").unwrap();
    let output = run(&["restow", "demo"]);
    assert_eq!(output.status.code(), Some(6), "output: {output:?}");
    assert!(target.is_file(), "target must not be removed");
    assert_eq!(fs::read_to_string(&target).unwrap(), original);
}

#[test]
fn test_status_and_verify_report_template_error() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir_all(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let conf = stau_dir.join("demo/.config/app/conf.tmpl");
    fs::create_dir_all(conf.parent().unwrap()).unwrap();
    fs::write(&conf, "x = {{ user.name }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(
        run(&["install", "demo", "--set", "user.name=Alice"])
            .status
            .success()
    );
    fs::write(&conf, "x = {{ missing.var }}\n").unwrap();

    let output = run(&["status", "--json", "demo"]);
    assert!(output.status.success(), "status --json: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["files"][0]["state"], "error");
    assert_eq!(value["packages"][0]["counts"]["error"], 1);

    let output = run(&["verify", "demo"]);
    assert_eq!(output.status.code(), Some(5), "verify: {output:?}");
}

#[test]
fn test_adopt_template_literal_syntax_fails_without_moving() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let workflow = target_dir.join(".workflow");
    fs::write(&workflow, "on: push\nstep: ${{ github.event }}\n").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args([
            "adopt",
            "pkg",
            workflow.to_str().unwrap(),
            "--target",
            target_dir.to_str().unwrap(),
            "--template",
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(6), "output: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("failed to render template"),
        "stderr: {stderr}"
    );
    assert!(
        stderr.contains(".workflow"),
        "stderr must name the file: {stderr}"
    );
    assert!(stderr.contains("undefined"), "stderr: {stderr}");
    assert!(
        !stderr.contains("cannot render adopted template"),
        "stderr must not double-name the path: {stderr}"
    );
    assert!(workflow.is_file(), "original target must be untouched");
    assert_eq!(
        fs::read_to_string(&workflow).unwrap(),
        "on: push\nstep: ${{ github.event }}\n"
    );
    assert!(
        !stau_dir.join("pkg").exists(),
        "nothing must be moved into the package"
    );
}

#[test]
fn test_adopt_template_multi_file_all_or_nothing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let good = target_dir.join(".good");
    let bad = target_dir.join(".bad");
    fs::write(&good, "hello {{ name }}\n").unwrap();
    fs::write(&bad, "on: ${{ github.event }}\n").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args([
            "adopt",
            "pkg",
            good.to_str().unwrap(),
            bad.to_str().unwrap(),
            "--template",
            "--set",
            "name=alice",
        ])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(6), "output: {output:?}");
    assert!(!good.is_symlink(), "good file must not be moved");
    assert_eq!(fs::read_to_string(&good).unwrap(), "hello {{ name }}\n");
    assert!(bad.is_file(), "bad target must be untouched");
    assert!(!stau_dir.join("pkg").exists(), "nothing must be moved");
}

#[test]
fn test_adopt_template_renders_captured_content() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();

    let source = target_dir.join("greet.sh");
    fs::write(&source, "#!/bin/sh\necho hi {{ name }}\n").unwrap();
    fs::set_permissions(&source, fs::Permissions::from_mode(0o755)).unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args([
            "adopt",
            "pkg",
            source.to_str().unwrap(),
            "--template",
            "--set",
            "name=alice",
        ])
        .output()
        .unwrap();

    assert!(output.status.success(), "adopt --template: {output:?}");

    // The original path is a rendered regular file, not a symlink.
    let target = target_dir.join("greet.sh");
    assert!(target.is_file(), "target must be a rendered regular file");
    assert!(!target.is_symlink(), "target must not be a symlink");
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "#!/bin/sh\necho hi alice\n"
    );
    assert_ne!(
        fs::metadata(&target).unwrap().permissions().mode() & 0o111,
        0,
        "rendered target must keep the executable bit"
    );

    // The package holds the raw template source, not the rendered bytes.
    let packaged = stau_dir.join("pkg/greet.sh.tmpl");
    assert_eq!(
        fs::read_to_string(&packaged).unwrap(),
        "#!/bin/sh\necho hi {{ name }}\n"
    );
}

#[test]
fn test_install_file_dir_collision_writes_nothing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir_all(stau_dir.join("pkg/foo")).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&xdg).unwrap();
    fs::write(stau_dir.join("pkg/foo.tmpl"), "x\n").unwrap();
    fs::write(stau_dir.join("pkg/foo/bar"), "y\n").unwrap();

    let output = Command::new(stau_binary())
        .env("STAU_DIR", &stau_dir)
        .env("STAU_TARGET", &target_dir)
        .env("XDG_CONFIG_HOME", &xdg)
        .args(["install", "pkg"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(1), "output: {output:?}");
    assert!(!target_dir.join("foo").exists(), "no partial render");
    assert!(!target_dir.join("foo/bar").exists());
}

#[test]
fn test_uninstall_removes_unreadable_render_target() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let xdg = temp_dir.path().join("xdg");
    fs::create_dir_all(stau_dir.join("pkg/.config")).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir_all(xdg.join("stau")).unwrap();
    fs::write(xdg.join("stau/machine.toml"), "[user]\nn = \"alice\"\n").unwrap();
    fs::write(stau_dir.join("pkg/.config/c.tmpl"), "x = {{ user.n }}\n").unwrap();

    let run = |args: &[&str]| {
        Command::new(stau_binary())
            .env("STAU_DIR", &stau_dir)
            .env("STAU_TARGET", &target_dir)
            .env("XDG_CONFIG_HOME", &xdg)
            .args(args)
            .output()
            .unwrap()
    };

    assert!(run(&["install", "pkg"]).status.success());
    let target = target_dir.join(".config/c");
    assert!(target.is_file());

    fs::set_permissions(&target, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&target).is_ok() {
        // Running as root, where permissions are not enforced.
        fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }

    let output = run(&["uninstall", "pkg"]);
    assert!(output.status.success(), "uninstall: {output:?}");
    assert!(!target.exists(), "unreadable target must still be removed");
}

// ---------------------------------------------------------------------------
// Setup hook freshness
// ---------------------------------------------------------------------------

/// Runs `stau` against `stau_dir`/`target_dir` with an isolated XDG state home
/// under `temp_dir`, so freshness state can be inspected and never leaks.
fn stau_freshness_in(
    temp_dir: &TempDir,
    stau_dir: &std::path::Path,
    target_dir: &std::path::Path,
    args: &[&str],
) -> std::process::Output {
    Command::new(stau_binary())
        .env("STAU_DIR", stau_dir)
        .env("STAU_TARGET", target_dir)
        .env("XDG_STATE_HOME", temp_dir.path().join("state"))
        .args(args)
        .output()
        .unwrap()
}

/// The path of the freshness state file for the isolated state home.
fn freshness_state_path(temp_dir: &TempDir) -> PathBuf {
    temp_dir
        .path()
        .join("state")
        .join("stau")
        .join("setup-freshness.toml")
}

/// Reads `setup_freshness` of the first package from a `status --json` run.
fn setup_freshness_of(
    temp_dir: &TempDir,
    stau_dir: &std::path::Path,
    target_dir: &std::path::Path,
    package: &str,
) -> String {
    let output = stau_freshness_in(
        temp_dir,
        stau_dir,
        target_dir,
        &["status", "--json", package],
    );
    assert!(output.status.success(), "status --json failed: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let package = &value["packages"][0];
    let field = package
        .get("setup_freshness")
        .unwrap_or_else(|| panic!("status JSON is missing setup_freshness: {value}"));
    field
        .as_str()
        .unwrap_or_else(|| panic!("setup_freshness is not a string: {field}"))
        .to_string()
}

#[test]
fn test_setup_freshness_unknown_without_baseline() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    // Reproduce an installation from before freshness tracking existed: the
    // link is already installed, but there is no machine-local baseline.
    std::os::unix::fs::symlink(stau_dir.join("vim/.vimrc"), target_dir.join(".vimrc")).unwrap();
    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["status", "--json", "vim"],
    );
    assert!(output.status.success(), "status failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["state"], "installed");
    assert_eq!(value["packages"][0]["setup_freshness"], "unknown");
    // Reading status must not have created any state.
    assert!(!freshness_state_path(&temp_dir).exists());
}

#[test]
fn test_setup_freshness_current_changed_and_back() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let setup_script = pkg_dir.join("setup.sh");
    create_script(&setup_script, "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );

    // The human report carries the same value.
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["status", "vim"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find(|line| line.contains("Setup freshness:"))
        .unwrap_or_else(|| panic!("status is missing the Setup freshness line: {stdout}"));
    assert!(line.contains("current"), "freshness line: {line}");

    // Editing setup.sh changes the fingerprint: the hook is stale now.
    create_script(&setup_script, "#!/bin/bash\necho edited\n");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "changed"
    );
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["status", "vim"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find(|line| line.contains("Setup freshness:"))
        .expect("Setup freshness line");
    assert!(line.contains("changed"), "freshness line: {line}");

    // Re-running the hook makes it current again.
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "reinstall failed: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );
}

#[test]
fn test_setup_freshness_not_applicable_without_hook() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    create_test_package(&stau_dir, "vim", &[".vimrc"]);

    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "not_applicable"
    );

    // Without a setup hook the human report says nothing about freshness.
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["status", "vim"]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        !stdout.contains("Setup freshness:"),
        "no freshness line expected: {stdout}"
    );
}

#[test]
fn test_setup_freshness_isolated_per_target() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_a = temp_dir.path().join("home-a");
    let target_b = temp_dir.path().join("home-b");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_a).unwrap();
    fs::create_dir(&target_b).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_a, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    // The baseline is scoped to the target it ran against.
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_a, "vim"),
        "current"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_b, "vim"),
        "unknown"
    );
}

#[test]
fn test_setup_freshness_isolated_per_repository() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir_a = temp_dir.path().join("dotfiles-a");
    let stau_dir_b = temp_dir.path().join("dotfiles-b");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir_a).unwrap();
    fs::create_dir(&stau_dir_b).unwrap();
    fs::create_dir(&target_dir).unwrap();

    for stau_dir in [&stau_dir_a, &stau_dir_b] {
        let pkg_dir = stau_dir.join("vim");
        fs::create_dir_all(&pkg_dir).unwrap();
        create_test_package(stau_dir, "vim", &[".vimrc"]);
        create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");
    }

    let output = stau_freshness_in(&temp_dir, &stau_dir_a, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    // Same package name, same target, different repository: no shared baseline.
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir_a, &target_dir, "vim"),
        "current"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir_b, &target_dir, "vim"),
        "unknown"
    );
}

#[test]
fn test_setup_freshness_ignores_config_only_changes() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    // Editing linked config never re-runs the hook and must not mark it stale.
    fs::write(stau_dir.join("vim/.vimrc"), "changed config\n").unwrap();
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );
}

#[test]
fn test_setup_freshness_preserves_baseline_on_failed_setup() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let setup_script = pkg_dir.join("setup.sh");
    let original = "#!/bin/bash\ntrue\n";
    create_script(&setup_script, original);

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );

    // A failing setup run must not establish a baseline or erase the old one.
    create_script(&setup_script, "#!/bin/bash\nexit 1\n");
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert_eq!(output.status.code(), Some(4), "failed setup: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "changed",
        "the old baseline must survive, reported against the new bytes"
    );

    // Restoring the exact executed bytes makes the old baseline current again.
    create_script(&setup_script, original);
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );
}

#[test]
fn test_setup_freshness_preserves_baseline_on_timeout() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let setup_script = pkg_dir.join("setup.sh");
    create_script(&setup_script, "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    // A timed-out setup never establishes a baseline.
    create_script(&setup_script, "#!/bin/bash\nsleep 30\n");
    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["install", "vim", "--script-timeout", "200ms"],
    );
    assert_eq!(output.status.code(), Some(4), "timed-out setup: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "changed"
    );
}

#[test]
fn test_setup_freshness_dry_run_does_not_record() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["install", "--dry-run", "vim"],
    );
    assert!(output.status.success(), "dry-run install: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown",
        "a dry run must not record a baseline"
    );
}

#[test]
fn test_setup_freshness_no_setup_does_not_record() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["install", "--no-setup", "vim"],
    );
    assert!(output.status.success(), "install --no-setup: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown",
        "a skipped setup must not record a baseline"
    );
}

#[test]
fn test_setup_freshness_nonexecutable_setup_does_not_record() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let setup_script = pkg_dir.join("setup.sh");
    create_script(&setup_script, "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    // A setup that stau cannot execute never runs, so it never records.
    fs::set_permissions(&setup_script, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(&setup_script, "#!/bin/bash\necho edited\n").unwrap();
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert_eq!(
        output.status.code(),
        Some(3),
        "nonexecutable setup: {output:?}"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "changed",
        "the skipped run must leave the old baseline in place"
    );
}

#[test]
fn test_setup_freshness_self_modifying_hook_records_nothing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let setup_script = pkg_dir.join("setup.sh");
    // The hook rewrites itself while it runs: the bytes it executed and the
    // bytes on disk afterwards differ, so no baseline may be recorded.
    create_script(
        &setup_script,
        "#!/bin/bash\necho '# touched' >> \"$0\"\ntrue\n",
    );

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("freshness"),
        "a warning is expected when the hook changes during the run: {stderr}"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown"
    );
}

#[test]
fn test_status_and_list_never_create_state() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    let marker = target_dir.join("hook-ran");
    create_script(
        &pkg_dir.join("setup.sh"),
        &format!("#!/bin/bash\ntouch {}\n", marker.display()),
    );

    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["status", "--json", "vim"],
    );
    assert!(output.status.success(), "status: {output:?}");
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["status", "vim"]);
    assert!(output.status.success(), "status: {output:?}");
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["list"]);
    assert!(output.status.success(), "list: {output:?}");

    assert!(
        !temp_dir.path().join("state").exists(),
        "read-only commands must never create state"
    );
    assert!(!marker.exists(), "read-only commands executed setup.sh");
}

#[test]
fn test_setup_freshness_corrupt_state_reports_unknown() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );

    let state_path = freshness_state_path(&temp_dir);
    let corrupt = "not [ valid toml";
    fs::write(&state_path, corrupt).unwrap();
    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["status", "--json", "vim"],
    );
    assert!(
        output.status.success(),
        "corrupt state must not fail status: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("freshness"), "warning expected: {stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(
        value["packages"][0]["setup_freshness"], "unknown",
        "corrupt state must never report current"
    );

    // Successful bookkeeping cannot repair a corrupt file by discarding the
    // old baselines. It warns, preserves the bytes, and leaves status unknown.
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(fs::read_to_string(&state_path).unwrap(), corrupt);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("previous setup freshness baseline"),
        "preservation warning expected: {stderr}"
    );
}

#[test]
fn test_setup_freshness_unwritable_state_warns_but_install_succeeds() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    // Make the state directory unwritable before the install records anything.
    let state_dir = temp_dir.path().join("state").join("stau");
    fs::create_dir_all(&state_dir).unwrap();
    fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o555)).unwrap();

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);

    if fs::write(state_dir.join("probe"), b"x").is_ok() {
        // Running as root, where permissions are not enforced.
        let _ = fs::remove_file(state_dir.join("probe"));
        fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(output.status.success(), "install failed: {output:?}");
        return;
    }

    assert!(
        output.status.success(),
        "a recording failure must not fail the install: {output:?}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("freshness"), "warning expected: {stderr}");

    fs::set_permissions(&state_dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown"
    );
}

#[test]
fn test_list_reports_setup_freshness() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let row = |args: &[&str]| {
        let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        stdout
            .lines()
            .find(|line| line.contains("vim"))
            .expect("vim row")
            .to_string()
    };

    // Unknown is worth showing without --long; current is not.
    let line = row(&["list"]);
    assert!(line.contains("setup unknown"), "row: {line}");
    let line = row(&["list", "--long"]);
    assert!(line.contains("setup unknown"), "row: {line}");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install: {output:?}");
    let line = row(&["list"]);
    assert!(!line.contains("setup current"), "row: {line}");
    let line = row(&["list", "--long"]);
    assert!(line.contains("setup current"), "row: {line}");

    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\necho edited\n");
    let line = row(&["list"]);
    assert!(line.contains("setup changed"), "row: {line}");
}

#[test]
fn test_restow_refreshes_setup_freshness() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir_all(&pkg_dir).unwrap();
    create_test_package(&stau_dir, "vim", &[".vimrc"]);
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install: {output:?}");

    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\necho edited\n");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "changed"
    );

    // Restow runs the setup hook through the same path as install.
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["restow", "vim"]);
    assert!(output.status.success(), "restow: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );
}

#[test]
fn test_setup_freshness_hook_only_package_keeps_shape() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("hookonly");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let freshness = |args: &[&str]| {
        let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, args);
        assert!(output.status.success(), "{args:?}: {output:?}");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let value: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
        value["packages"][0].clone()
    };

    // hook_only describes the package shape; freshness is separate from it.
    let package = freshness(&["status", "--json", "hookonly"]);
    assert_eq!(package["state"], "hook_only");
    assert_eq!(package["setup_freshness"], "unknown");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "hookonly"]);
    assert!(output.status.success(), "install: {output:?}");
    let package = freshness(&["status", "--json", "hookonly"]);
    assert_eq!(package["state"], "hook_only", "link health must not change");
    assert_eq!(package["setup_freshness"], "current");
}

#[test]
fn test_setup_freshness_same_bytes_replacement_records_nothing() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    let setup = pkg_dir.join("setup.sh");
    create_script(
        &setup,
        "#!/bin/bash\ncp \"$0\" \"$0.replacement\"\nmv \"$0.replacement\" \"$0\"\n",
    );
    let original = fs::read(&setup).unwrap();

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(fs::read(&setup).unwrap(), original);
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown",
        "identical bytes do not prove that the same file version ran"
    );
}

#[test]
fn test_setup_freshness_requires_a_readable_pre_run_observation() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    let setup = pkg_dir.join("setup.sh");
    // The kernel runs `/bin/sh interpreter.sh setup.sh`. The custom interpreter
    // ignores the execute-only input ($1), replaces it with readable bytes, and
    // exits successfully.
    let interpreter = temp_dir.path().join("interpreter.sh");
    fs::write(
        &interpreter,
        "chmod 644 \"$1\"\nprintf replacement > \"$1\"\n",
    )
    .unwrap();
    create_script(
        &setup,
        &format!("#!/bin/sh {}\nignored\n", interpreter.display()),
    );
    fs::set_permissions(&setup, fs::Permissions::from_mode(0o111)).unwrap();
    assert!(
        fs::read(&setup).is_err(),
        "this regression requires an execute-only hook"
    );

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(fs::read_to_string(&setup).unwrap(), "replacement");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown",
        "post-run bytes alone must never establish a baseline"
    );
}

#[test]
fn test_setup_freshness_rejects_target_identity_changed_by_hook() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let home_a = temp_dir.path().join("home-a");
    let home_b = temp_dir.path().join("home-b");
    let active = temp_dir.path().join("active");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&home_a).unwrap();
    fs::create_dir(&home_b).unwrap();
    std::os::unix::fs::symlink(&home_a, &active).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(
        &pkg_dir.join("setup.sh"),
        &format!(
            "#!/bin/bash\nrm {}\nln -s {} {}\n",
            active.display(),
            home_b.display(),
            active.display()
        ),
    );

    let output = stau_freshness_in(&temp_dir, &stau_dir, &active, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(fs::canonicalize(&active).unwrap(), home_b);
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &active, "vim"),
        "unknown",
        "a run against home-a must not credit home-b"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &home_a, "vim"),
        "unknown"
    );
}

#[test]
fn test_setup_freshness_rejects_package_identity_changed_by_hook() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    let source_a = temp_dir.path().join("source-a");
    let source_b = temp_dir.path().join("source-b");
    let package_link = stau_dir.join("vim");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    fs::create_dir(&source_a).unwrap();
    fs::create_dir(&source_b).unwrap();
    std::os::unix::fs::symlink(&source_a, &package_link).unwrap();

    let script = format!(
        "#!/bin/bash\nrm {}\nln -s {} {}\n",
        package_link.display(),
        source_b.display(),
        package_link.display()
    );
    create_script(&source_a.join("setup.sh"), &script);
    create_script(&source_b.join("setup.sh"), &script);

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(fs::canonicalize(&package_link).unwrap(), source_b);
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "unknown",
        "a run from source-a must not credit source-b"
    );
}

#[test]
fn test_setup_freshness_package_spelling_shares_one_identity() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim/"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim/"),
        "current"
    );
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["list", "--long"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let row = stdout.lines().find(|line| line.contains("vim")).unwrap();
    assert!(row.contains("setup current"), "list row: {row}");
}

#[test]
fn test_setup_freshness_non_utf8_targets_do_not_share_baselines() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_fe = temp_dir
        .path()
        .join(PathBuf::from(OsString::from_vec(b"home-\xfe".to_vec())));
    let target_ff = temp_dir
        .path()
        .join(PathBuf::from(OsString::from_vec(b"home-\xff".to_vec())));
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_fe).unwrap();
    fs::create_dir(&target_ff).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    let setup = pkg_dir.join("setup.sh");
    create_script(&setup, "#!/bin/bash\n# first\ntrue\n");
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_fe, &["install", "vim"]);
    assert!(output.status.success(), "first install failed: {output:?}");

    create_script(&setup, "#!/bin/bash\n# second\ntrue\n");
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_ff, &["install", "vim"]);
    assert!(output.status.success(), "second install failed: {output:?}");

    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_fe, "vim"),
        "changed",
        "home-ff's successful run must not be credited to home-fe"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_ff, "vim"),
        "current"
    );
}

#[test]
fn test_setup_freshness_malformed_fingerprint_is_corrupt_state() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");

    let state_path = freshness_state_path(&temp_dir);
    let mut contents = fs::read_to_string(&state_path).unwrap();
    let prefix = "fingerprint = \"";
    let start = contents.find(prefix).expect("fingerprint field") + prefix.len();
    let len = contents[start..].find('"').expect("fingerprint value");
    contents.replace_range(start..start + len, "deadbeef");
    fs::write(&state_path, contents).unwrap();

    let output = stau_freshness_in(
        &temp_dir,
        &stau_dir,
        &target_dir,
        &["status", "--json", "vim"],
    );
    assert!(output.status.success(), "status failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&output.stdout)).expect("valid JSON");
    assert_eq!(value["packages"][0]["setup_freshness"], "unknown");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("fingerprint"),
        "malformed digest diagnostic expected: {stderr}"
    );
}

#[test]
fn test_setup_freshness_missing_and_unreadable_state_diagnostics() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();
    let pkg_dir = stau_dir.join("vim");
    fs::create_dir(&pkg_dir).unwrap();
    create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["status", "vim"]);
    assert!(output.status.success(), "status failed: {output:?}");
    assert!(
        output.stderr.is_empty(),
        "a missing state file is normal, not a warning: {output:?}"
    );

    let state_path = freshness_state_path(&temp_dir);
    fs::create_dir_all(&state_path).unwrap();
    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["status", "vim"]);
    assert!(output.status.success(), "status failed: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot read setup freshness state"),
        "unreadable state diagnostic expected: {stderr}"
    );
    assert!(setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim") == "unknown");
}

#[test]
fn test_setup_freshness_record_preserves_unreadable_state_and_other_entries() {
    let temp_dir = TempDir::new().unwrap();
    let stau_dir = temp_dir.path().join("dotfiles");
    let target_dir = temp_dir.path().join("home");
    fs::create_dir(&stau_dir).unwrap();
    fs::create_dir(&target_dir).unwrap();

    for package in ["vim", "git"] {
        let pkg_dir = stau_dir.join(package);
        fs::create_dir(&pkg_dir).unwrap();
        create_script(&pkg_dir.join("setup.sh"), "#!/bin/bash\ntrue\n");
        let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", package]);
        assert!(
            output.status.success(),
            "install {package} failed: {output:?}"
        );
    }
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current",
        "recording git must preserve vim's unrelated baseline"
    );
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "git"),
        "current"
    );

    let state_path = freshness_state_path(&temp_dir);
    let saved = temp_dir.path().join("saved-state");
    fs::rename(&state_path, &saved).unwrap();
    fs::create_dir(&state_path).unwrap();
    let baseline = fs::read_to_string(&saved).unwrap();

    let output = stau_freshness_in(&temp_dir, &stau_dir, &target_dir, &["install", "vim"]);
    assert!(output.status.success(), "install failed: {output:?}");
    assert!(state_path.is_dir(), "unreadable state must not be replaced");
    assert_eq!(fs::read_to_string(&saved).unwrap(), baseline);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("cannot read setup freshness state"),
        "the read failure must be diagnosed rather than treated as missing state: {stderr}"
    );
    assert!(
        stderr.contains("previous setup freshness baseline"),
        "preservation warning expected: {stderr}"
    );

    fs::remove_dir(&state_path).unwrap();
    fs::rename(&saved, &state_path).unwrap();
    assert_eq!(
        setup_freshness_of(&temp_dir, &stau_dir, &target_dir, "vim"),
        "current"
    );
}
