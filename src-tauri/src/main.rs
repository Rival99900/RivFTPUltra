#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The window. Everything it does is in `rivftp-core`; this file only carries messages.

use std::sync::Arc;

use rivftp_core::{App, Error};
use serde_json::{Value, json};
use tauri::{Emitter, Manager, RunEvent, State};

#[tauri::command]
async fn call(app: State<'_, Arc<App>>, name: String, args: Value) -> Result<Value, Error> {
    app.call(&name, args).await
}

fn main() {
    let window = tauri::Builder::default()
        .setup(|setup| {
            let handle = setup.handle().clone();
            let events = Arc::new(move |name: &str, data: Value| {
                handle.emit("engine", json!({ "name": name, "data": data })).ok();
            });
            let engine = tauri::async_runtime::block_on(async { App::new(App::default_dir(), events) });
            setup.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call])
        .build(tauri::generate_context!())
        .expect("the window can be created");
    window.run(|handle, event| {
        if let RunEvent::Exit = event {
            let engine = handle.state::<Arc<App>>().inner().clone();
            tauri::async_runtime::block_on(async move { engine.shut_down().await });
        }
    });
}
