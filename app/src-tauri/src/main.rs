//! Application de bureau Keegan : une fenêtre Tauri qui expose l'API de
//! `keegan-view` à l'interface React par une seule commande, `call`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use keegan_view::api::Api;
use tauri::ipc::Response;

/// Appel générique : `name` et arguments JSON ; renvoie des octets bruts (JSON ou
/// binaire) sans conversion, reçus comme `ArrayBuffer` côté interface. Exécuté
/// hors du fil principal pour ne jamais bloquer la fenêtre.
#[tauri::command(async)]
fn call(
    state: tauri::State<'_, Api>,
    name: String,
    args: Option<serde_json::Value>,
) -> Result<Response, String> {
    let args = args.unwrap_or(serde_json::Value::Null);
    state.call(&name, &args).map(Response::new)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Api::new())
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Keegan");
}
