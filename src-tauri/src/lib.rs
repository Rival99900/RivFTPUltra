//! The window. Everything it does is in `rivftp-core`; these files only carry messages, and add
//! what belongs to the app itself, such as its updates.

#[cfg(desktop)]
mod update;

use std::sync::Arc;

use rivftp_core::{App, Error};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

#[tauri::command]
async fn call(handle: AppHandle, app: State<'_, Arc<App>>, name: String, args: Value) -> Result<Value, Error> {
    match name.as_str() {
        #[cfg(desktop)]
        "update.possible" => Ok(update::possible().into()),
        #[cfg(desktop)]
        "update.check" => update::check(&handle).await,
        #[cfg(desktop)]
        "update.install" => update::install(&handle, &app).await,
        #[cfg(mobile)]
        "link.open" => {
            use tauri_plugin_opener::OpenerExt;
            // The three stores of iPhones open with an address of their own.
            let known = ["https://", "http://", "sidestore://", "altstore://", "livecontainer://"];
            let url = args["url"].as_str().filter(|url| known.iter().any(|start| url.starts_with(start)));
            let url = url.ok_or_else(|| Error::new("bad_request", "url"))?;
            let opened = handle.opener().open_url(url, None::<&str>);
            opened.map(|()| Value::Null).map_err(|error| Error::new("system", error.to_string()))
        }
        _ => {
            let _ = &handle;
            app.call(&name, args).await
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_opener::init());
    let window = builder
        .setup(|setup| {
            let handle = setup.handle().clone();
            let events = Arc::new(move |name: &str, data: Value| {
                handle.emit("engine", json!({ "name": name, "data": data })).ok();
            });
            #[cfg(desktop)]
            let dir = App::default_dir();
            #[cfg(mobile)]
            let dir = setup.path().app_data_dir()?;
            let engine = tauri::async_runtime::block_on(async { App::new(dir, events) });
            setup.manage(engine);
            #[cfg(desktop)]
            update::tidy();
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
