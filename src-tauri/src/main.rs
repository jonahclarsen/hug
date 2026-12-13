use std::process::Command;

fn main() {
    if std::env::var_os("HUG_DEV_SUPERVISOR").is_some() {
        let repo = std::env::var("HUG_REPO").expect("HUG_REPO");
        let pnpm = std::env::var("HUG_PNPM").expect("HUG_PNPM");
        let runner = format!("{repo}/scripts/dev-app-runner.sh");
        let status = Command::new(pnpm)
            .args(["tauri", "dev", "--port", "64347", "--runner", &runner])
            .current_dir(repo)
            .env_remove("HUG_DEV_SUPERVISOR")
            .status()
            .expect("start Hug development watcher");
        std::process::exit(status.code().unwrap_or(1));
    }
    hug_lib::run();
}
