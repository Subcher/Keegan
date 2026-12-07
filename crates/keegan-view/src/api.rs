//! Point d'entrée unique de l'interface : `call(nom, arguments JSON)`.
//!
//! Chaque appel renvoie des octets : JSON UTF-8 pour les réponses structurées,
//! format binaire (voir [`crate::snapshot`] et [`crate::analysis`]) pour les
//! données volumineuses. L'application Tauri et le serveur `keegan-serve` exposent
//! exactement ces appels.
//!
//! | appel            | arguments                                   | réponse            |
//! |------------------|---------------------------------------------|--------------------|
//! | `status`         | —                                           | JSON [`Status`]    |
//! | `default_params` | —                                           | JSON paramètres    |
//! | `presets`        | —                                           | JSON préréglages   |
//! | `param_docs`     | —                                           | JSON documentation |
//! | `new`            | `seed`, `params` (partiel accepté)          | JSON `null`        |
//! | `play`, `pause`  | —                                           | JSON `null`        |
//! | `step`           | `n` (défaut 1)                              | JSON `null`        |
//! | `speed`          | `tps` (0 = maximum)                         | JSON `null`        |
//! | `temperature`    | `offset` (°C)                               | JSON `null`        |
//! | `catastrophe`    | `fraction` dans [0, 1]                      | JSON `null`        |
//! | `record`         | `dir`, `interval`, `map_every`, `bins`      | JSON `null`        |
//! | `stop_record`    | —                                           | JSON `null`        |
//! | `open`           | `dir`                                       | JSON `null`        |
//! | `save`           | `path`                                      | JSON `null`        |
//! | `planet`         | —                                           | binaire `KGP1`     |
//! | `frame`          | `seen` : numéro de la dernière image reçue  | `seq u64` + `KGF1`, ou vide |
//! | `history`        | `dir`                                       | JSON [`crate::analysis::HistoryView`] |
//! | `history_map`    | `dir`, `index`                              | binaire `KGM1`     |
//! | `history_planet` | `dir`                                       | binaire `KGP1`     |
//! | `export`         | `dir`, `to` (défaut `dir/export`)           | JSON liste de fichiers |

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use keegan_core::history::{History, RecordSettings};
use keegan_core::run_dir::load_history;
use keegan_core::SimParams;
use serde::Serialize;
use serde_json::Value;

use crate::analysis;
use crate::controller::{Command, Simulation};
use crate::presets;

/// Nombre d'histoires gardées en mémoire (comparaison de runs).
const HISTORY_CACHE: usize = 4;

/// État partagé de l'interface : la simulation et les histoires chargées.
pub struct Api {
    pub sim: Simulation,
    histories: Mutex<Vec<(PathBuf, Arc<History>)>>,
}

impl Default for Api {
    fn default() -> Self {
        Api::new()
    }
}

fn json<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(v).map_err(|e| e.to_string())
}

fn ok() -> Result<Vec<u8>, String> {
    Ok(b"null".to_vec())
}

fn arg<'a>(args: &'a Value, name: &str) -> Result<&'a Value, String> {
    args.get(name)
        .filter(|v| !v.is_null())
        .ok_or_else(|| format!("argument manquant : {name}"))
}

fn f64_arg(args: &Value, name: &str) -> Result<f64, String> {
    arg(args, name)?
        .as_f64()
        .ok_or_else(|| format!("{name} : nombre attendu"))
}

fn u64_arg(args: &Value, name: &str, default: Option<u64>) -> Result<u64, String> {
    match args.get(name).filter(|v| !v.is_null()) {
        None => default.ok_or_else(|| format!("argument manquant : {name}")),
        Some(v) => v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
            .ok_or_else(|| format!("{name} : entier positif attendu")),
    }
}

fn path_arg(args: &Value, name: &str) -> Result<PathBuf, String> {
    let s = arg(args, name)?
        .as_str()
        .ok_or_else(|| format!("{name} : chemin attendu"))?;
    if s.trim().is_empty() {
        return Err(format!("{name} : chemin vide"));
    }
    Ok(PathBuf::from(s))
}

impl Api {
    pub fn new() -> Api {
        Api {
            sim: Simulation::spawn(),
            histories: Mutex::new(Vec::new()),
        }
    }

    /// Histoire d'un dossier de run, relue depuis le disque si `reload`.
    fn history(&self, dir: &Path, reload: bool) -> Result<Arc<History>, String> {
        let mut cache = self.histories.lock().unwrap();
        if let Some(pos) = cache.iter().position(|(p, _)| p == dir) {
            if !reload {
                return Ok(Arc::clone(&cache[pos].1));
            }
            cache.remove(pos);
        }
        let h =
            Arc::new(load_history(dir).map_err(|e| format!("lecture de {} : {e}", dir.display()))?);
        cache.push((dir.to_path_buf(), Arc::clone(&h)));
        if cache.len() > HISTORY_CACHE {
            cache.remove(0);
        }
        Ok(h)
    }

    /// Exécute un appel.
    pub fn call(&self, name: &str, args: &Value) -> Result<Vec<u8>, String> {
        let sim = &self.sim;
        match name {
            "status" => json(&sim.status()),
            "default_params" => json(&SimParams::default()),
            "presets" => json(&presets::all()),
            "param_docs" => json(&crate::docs::param_docs()),
            "new" => {
                let seed = u64_arg(args, "seed", Some(1))?;
                let params: SimParams = match args.get("params") {
                    Some(v) if !v.is_null() => serde_json::from_value(v.clone())
                        .map_err(|e| format!("paramètres invalides : {e}"))?,
                    _ => SimParams::default(),
                };
                sim.send(Command::New {
                    seed,
                    params: Box::new(params),
                })?;
                ok()
            }
            "play" => sim.send(Command::Play).and_then(|_| ok()),
            "pause" => sim.send(Command::Pause).and_then(|_| ok()),
            "step" => {
                let n = u64_arg(args, "n", Some(1))?.min(1_000_000);
                sim.send(Command::Step(n))?;
                ok()
            }
            "speed" => {
                sim.send(Command::SetSpeed(f64_arg(args, "tps")?))?;
                ok()
            }
            "temperature" => {
                sim.send(Command::SetTemperatureOffset(f64_arg(args, "offset")?))?;
                ok()
            }
            "catastrophe" => {
                sim.send(Command::Catastrophe(f64_arg(args, "fraction")?))?;
                ok()
            }
            "record" => {
                let d = RecordSettings::default();
                let settings = RecordSettings {
                    interval: u64_arg(args, "interval", Some(d.interval as u64))? as u32,
                    map_every: u64_arg(args, "map_every", Some(d.map_every as u64))? as u32,
                    bins: u64_arg(args, "bins", Some(d.bins as u64))? as u32,
                };
                sim.send(Command::Record {
                    dir: path_arg(args, "dir")?,
                    settings,
                })?;
                ok()
            }
            "stop_record" => sim.send(Command::StopRecord).and_then(|_| ok()),
            "open" => sim
                .send(Command::Open(path_arg(args, "dir")?))
                .and_then(|_| ok()),
            "save" => sim
                .send(Command::SaveTo(path_arg(args, "path")?))
                .and_then(|_| ok()),
            "planet" => Ok(sim.planet().as_ref().clone()),
            "creature" => json(&sim.inspect(u64_arg(args, "id", None)?)?),
            "frame" => {
                let seen = u64_arg(args, "seen", Some(0))?;
                Ok(match sim.frame_after(seen) {
                    None => Vec::new(),
                    Some((seq, f)) => {
                        let mut out = Vec::with_capacity(8 + f.len());
                        out.extend_from_slice(&seq.to_le_bytes());
                        out.extend_from_slice(&f);
                        out
                    }
                })
            }
            "history" => {
                let dir = path_arg(args, "dir")?;
                let h = self.history(&dir, true)?;
                json(&analysis::view(&h))
            }
            "history_map" => {
                let dir = path_arg(args, "dir")?;
                let index = u64_arg(args, "index", None)? as usize;
                let h = self.history(&dir, false)?;
                analysis::encode_map(&h, index)
            }
            "history_planet" => {
                let dir = path_arg(args, "dir")?;
                let h = self.history(&dir, false)?;
                analysis::encode_history_planet(&h)
            }
            "export" => {
                let dir = path_arg(args, "dir")?;
                let to = match args.get("to").and_then(Value::as_str) {
                    Some(s) if !s.trim().is_empty() => PathBuf::from(s),
                    _ => dir.join("export"),
                };
                let h = self.history(&dir, true)?;
                json(&analysis::export(&h, &to)?)
            }
            _ => Err(format!("appel inconnu : {name}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn small() -> Value {
        json!({ "world": { "width": 24, "height": 16 }, "creatures": { "initial_count": 40 } })
    }

    #[test]
    fn appels() {
        let api = Api::new();
        assert!(api.call("inconnu", &Value::Null).is_err());
        assert!(api.call("play", &Value::Null).is_err());
        let p: Value =
            serde_json::from_slice(&api.call("default_params", &Value::Null).unwrap()).unwrap();
        assert!(p.get("world").is_some());
        api.call("new", &json!({ "seed": 5, "params": small() }))
            .unwrap();
        let st: Value = serde_json::from_slice(&api.call("status", &Value::Null).unwrap()).unwrap();
        assert_eq!(st["seed"], 5);
        assert_eq!(st["params"]["world"]["width"], 24);
        assert!(!api.call("planet", &Value::Null).unwrap().is_empty());
        let f = api.call("frame", &json!({ "seen": 0 })).unwrap();
        let seq = u64::from_le_bytes(f[..8].try_into().unwrap());
        assert_eq!(&f[8..12], b"KGF1");
        assert!(api
            .call("frame", &json!({ "seen": seq }))
            .unwrap()
            .is_empty());
        api.call("step", &json!({ "n": 3 })).unwrap();
        let c: Value =
            serde_json::from_slice(&api.call("creature", &json!({ "id": 0 })).unwrap()).unwrap();
        if !c.is_null() {
            assert_eq!(c["id"], 0);
            assert_eq!(c["genes"].as_array().unwrap().len(), 8);
            assert!(c["dna"].as_str().unwrap().starts_with("GCGCTATAAA"));
        }
        let none: Value =
            serde_json::from_slice(&api.call("creature", &json!({ "id": 999_999 })).unwrap())
                .unwrap();
        assert!(none.is_null());
        assert!(api
            .call("new", &json!({ "params": { "world": { "width": 1 } } }))
            .is_err());
        assert!(api.call("speed", &json!({})).is_err());
    }

    #[test]
    fn analyse_d_un_run() {
        let dir = std::env::temp_dir().join(format!("keegan-api-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let api = Api::new();
        api.call("new", &json!({ "seed": 2, "params": small() }))
            .unwrap();
        let d = dir.to_str().unwrap();
        api.call(
            "record",
            &json!({ "dir": d, "interval": 10, "map_every": 2 }),
        )
        .unwrap();
        api.call("step", &json!({ "n": 100 })).unwrap();
        api.call("stop_record", &Value::Null).unwrap();
        let v: Value =
            serde_json::from_slice(&api.call("history", &json!({ "dir": d })).unwrap()).unwrap();
        assert_eq!(v["samples"]["tick"].as_array().unwrap().len(), 11);
        assert_eq!(v["maps"].as_array().unwrap().len(), 6);
        let m = api
            .call("history_map", &json!({ "dir": d, "index": 1 }))
            .unwrap();
        assert_eq!(&m[..4], b"KGM1");
        assert!(api
            .call("history_map", &json!({ "dir": d, "index": 99 }))
            .is_err());
        let p = api.call("history_planet", &json!({ "dir": d })).unwrap();
        assert_eq!(&p[..4], b"KGP1");
        let files: Vec<String> =
            serde_json::from_slice(&api.call("export", &json!({ "dir": d })).unwrap()).unwrap();
        assert_eq!(files.len(), 6);
        drop(api);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
