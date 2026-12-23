mod adapters;
mod agents;
mod chat;
mod quality;
mod exec;
mod conductor;
mod delegate;
mod memory;
mod campaign;
mod video_tools;
mod office;
mod conversations;
mod resources;
mod capabilities;
mod knowledge;
mod secrets;
mod commands;
mod db;
mod lab;
mod lab_commands;
mod lab_scenarios;
mod models;
mod project_intel;
mod settings_commands;
mod workspace;
mod workspace_contract;

use db::Db;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    exec::extend_path();
    let app_dir = dirs_next();
    std::fs::create_dir_all(&app_dir).expect("cannot create app data dir");
    let conn = db::init(&app_dir);

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Db(std::sync::Mutex::new(conn)))
        .manage(lab::LabState::default())
        .manage(office::OfficeState::default())
        .manage(memory::MemoryState::default())
        .setup(|app| {
            use tauri::Manager;
            // Register the canonical Cuentacolores repo (read-only) and refresh its snapshot in the background.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let db = handle.state::<Db>();
                let (pid, alejandro) = {
                    let conn = db.0.lock().unwrap();
                    chat::recover_pending(&conn);
                    exec::recover(&conn);
                    agents::recover_interrupted(&conn);
                    // Move a legacy plaintext API key into the Keychain; on failure the key stays put.
                    if let Err(e) = secrets::migrate_plaintext(&conn, &secrets::Keychain) {
                        eprintln!("secret migration skipped: {e}");
                    }
                    (project_intel::ensure_cuentacolores(&conn), knowledge::ensure_alejandro(&conn))
                };
                if let Some(pid) = pid {
                    let _ = project_intel::scan_project_inner(&db, &pid);
                }
                // Existing client work is imported as pending knowledge: nothing is active until reviewed.
                if let Some(pid) = alejandro {
                    let _ = project_intel::scan_project_inner(&db, &pid);
                }
                // The office discovers machines, executors, models and tools in the background.
                office::spawn_background(handle.clone());
            memory::spawn_background(handle.clone());
                campaign::resume_all(&handle);
                use tauri::Emitter;
                let _ = handle.emit("studio://data-changed", ());
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            campaign::campaign_create, campaign::campaign_start, campaign::campaign_floor, campaign::campaign_piece_media, campaign::media_folders, campaign::media_folder_add, campaign::media_folder_remove, campaign::campaign_list, campaign::campaign_get, campaign::campaign_set_config, campaign::campaign_set_state, campaign::campaign_run_phase, campaign::campaign_attach_exports, campaign::campaign_review_phase, campaign::campaign_piece_update, campaign::campaign_piece_spec, campaign::campaign_claim_set, campaign::campaign_publication, campaign::campaign_guide, campaign::campaign_revise, campaign::campaign_image,
            memory::memory_status, memory::memory_sync, memory::memory_search, office::office_state, office::office_rediscover, office::office_set_mode, office::office_allow_executor,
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
            project_intel::scan_project,
            project_intel::get_project_intel,
            chat::chat_thread,
            chat::chat_route_preview,
            secrets::set_secret,
            secrets::delete_secret,
            secrets::secret_status,
            knowledge::knowledge_list,
            knowledge::knowledge_item,
            knowledge::knowledge_review,
            conversations::knowledge_import_export,
            resources::resources_overview,
            exec::exec_playbooks,
            exec::exec_start,
            exec::exec_list,
            exec::exec_review,
            exec::exec_cancel,
            exec::exec_retry,
            exec::exec_revise,
            conductor::conductor_undo,
            conductor::conductor_start,
            exec::exec_screenshot,
            capabilities::capabilities_list,
            capabilities::capability_test,
            chat::chat_models,
            chat::ai_control,
            chat::chat_send,
            chat::chat_make_task,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Studio OS");
}

fn dirs_next() -> std::path::PathBuf {
    // Local-first: keep everything under the user's Application Support folder.
    // STUDIO_OS_DATA_DIR lets tests and previews run against a copy without touching the live data.
    if let Some(dir) = std::env::var_os("STUDIO_OS_DATA_DIR") {
        return std::path::PathBuf::from(dir);
    }
    let base = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("Library/Application Support/studio-os")
}