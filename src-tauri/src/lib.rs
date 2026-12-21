mod agents;
mod commands;
mod db;
mod lab;
mod lab_commands;
mod lab_scenarios;
mod models;
mod settings_commands;
mod workspace;
mod workspace_contract;

use db::Db;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_dir = dirs_next();
    std::fs::create_dir_all(&app_dir).expect("cannot create app data dir");
    let conn = db::init(&app_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Db(std::sync::Mutex::new(conn)))
        .manage(lab::LabState::default())
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::create_project,
            commands::update_project,
            commands::delete_project,
            commands::create_task,
            commands::update_task,
            commands::delete_task,
            commands::create_client,
            commands::update_client,
            commands::delete_client,
            commands::create_idea,
            commands::update_idea,
            commands::delete_idea,
            commands::create_calendar_event,
            commands::delete_calendar_event,
            commands::update_setting,
            commands::run_agent_task,
            commands::finish_run,
            commands::approve_run,
            commands::set_agent_status,
            commands::set_agent_autonomy,
            commands::clear_sample_data,
            commands::get_workspace_sessions,
            settings_commands::app_info,
            settings_commands::usage_summary,
            settings_commands::workspace_info,
            lab_commands::lab_overview,
            lab_commands::lab_discover,
            lab_commands::lab_check_model,
            lab_commands::lab_check_rayito,
            lab_commands::lab_run,
            lab_commands::lab_cancel,
            lab_commands::lab_review,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Studio OS");
}

fn dirs_next() -> std::path::PathBuf {
    // Local-first: keep everything under the user's Application Support folder.
    let base = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("Library/Application Support/studio-os")
}