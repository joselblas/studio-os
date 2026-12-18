//! Tauri commands for the AI Model TestSuite. All blocking work runs off the UI thread.

use crate::db::Db;
use crate::lab::{self, LabState};
use serde_json::{json, Value};
use tauri::{Emitter, Manager};

fn app_dir(app: &tauri::AppHandle) -> std::path::PathBuf {
    let _ = app;
    lab::app_dir_default()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn lab_overview(app: tauri::AppHandle, run_id: Option<String>) -> Result<Value, String> {
    blocking(move || {
        let db = app.state::<Db>();
        let st = app.state::<LabState>();
        let c = db.0.lock().map_err(|e| e.to_string())?;
        Ok(lab::overview(&c, &st, run_id.as_deref()))
    })
    .await?
}

#[tauri::command]
pub async fn lab_discover(app: tauri::AppHandle) -> Result<Value, String> {
    blocking(move || lab::discover(&app.state::<Db>().0)).await
}

#[tauri::command]
pub async fn lab_check_model(app: tauri::AppHandle, model: String) -> Result<Value, String> {
    blocking(move || lab::diagnose(&app.state::<Db>().0, &model)).await
}

#[tauri::command]
pub async fn lab_check_rayito(app: tauri::AppHandle) -> Result<Value, String> {
    blocking(move || {
        let db = app.state::<Db>();
        let rep = lab::discover(&db.0);
        let mut out = json!({"discovery": rep, "models": {}});
        if let Some(names) = rep["rayito"]["models"].as_array() {
            for n in names {
                let id = format!("rayito/{}", n.as_str().unwrap_or(""));
                out["models"][&id] = lab::diagnose(&db.0, &id);
            }
        }
        out
    })
    .await
}

#[tauri::command]
pub async fn lab_run(app: tauri::AppHandle, models: Vec<String>, scenarios: Vec<String>, reps: Option<i64>) -> Result<Vec<String>, String> {
    let reps = reps.unwrap_or(1).clamp(1, 10);
    let a2 = app.clone();
    let ids = blocking(move || {
        let db = a2.state::<Db>();
        let st = a2.state::<LabState>();
        lab::enqueue(&db.0, &st, &models, &scenarios, reps)
    })
    .await??;
    // Worker thread drains the queue sequentially; a second call just appends to the queue.
    let a3 = app.clone();
    std::thread::spawn(move || {
        let db = a3.state::<Db>();
        let st = a3.state::<LabState>();
        let dir = app_dir(&a3);
        let a4 = a3.clone();
        lab::drain_queue(&db.0, &st, &dir, &move |v| {
            let _ = a4.emit("lab://update", v);
        });
        let _ = a3.emit("lab://update", json!({"status": "idle"}));
    });
    Ok(ids)
}

#[tauri::command]
pub async fn lab_cancel(app: tauri::AppHandle, run_id: String) -> Result<(), String> {
    blocking(move || lab::cancel(&app.state::<Db>().0, &app.state::<LabState>(), &run_id)).await
}

#[tauri::command]
pub async fn lab_review(app: tauri::AppHandle, run_id: String, verdict: String, comment: String, override_score: Option<f64>) -> Result<(), String> {
    blocking(move || {
        let db = app.state::<Db>();
        let c = db.0.lock().map_err(|e| e.to_string())?;
        lab::review(&c, &run_id, &verdict, &comment, override_score)
    })
    .await?
}
