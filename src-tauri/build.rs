fn main() {
    // Build information shown in Settings > About. Missing git (e.g. a source tarball) is reported as unavailable.
    let sha = std::process::Command::new("git").args(["rev-parse", "--short", "HEAD"]).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    println!("cargo:rustc-env=STUDIO_OS_GIT_SHA={sha}");
    println!("cargo:rustc-env=STUDIO_OS_BUILD_DATE={}", chrono_free_date());
    println!("cargo:rerun-if-changed=../.git/HEAD");
    tauri_build::build()
}

fn chrono_free_date() -> String {
    std::process::Command::new("date").args(["-u", "+%Y-%m-%d"]).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}
