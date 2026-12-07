//! `keegan` : lance un run en ligne de commande, l'enregistre, le reprend et
//! exporte son histoire.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use keegan_core::biome::Biome;
use keegan_core::export;
use keegan_core::genome::Trait;
use keegan_core::history::RecordSettings;
use keegan_core::params::ClimateMode;
use keegan_core::run_dir::{load_history, RunDir};
use keegan_core::{SimParams, StateHash, Stats, World};

const USAGE: &str = "\
Usage :
  keegan [run] [options]        lance un run et affiche des statistiques
  keegan export DOSSIER [--to SORTIE]
                                exporte l'histoire d'un run enregistré
                                (CSV et arbre Newick ; SORTIE = DOSSIER/export)
  keegan info DOSSIER           résume un run enregistré

Options de run :
  --seed N           graine du run (défaut : 1)
  --ticks N          nombre total de ticks à atteindre (défaut : 5000)
  --report-every N   intervalle entre deux lignes de statistiques (défaut : 250)
  --width N          largeur de la carte en hexagones (défaut : 128)
  --height N         hauteur de la carte en hexagones (défaut : 80)
  --no-wrap          désactive le bouclage horizontal
  --climate MODE     climat : fixed, seasonal (défaut) ou drift
  --initial N        nombre de créatures initiales (défaut : 400)
  --max-pop N        plafond de population (défaut : 20000)
  --params FICHIER   charge les paramètres depuis un fichier JSON (les champs
                     absents gardent leur valeur par défaut ; les options
                     ci-dessus s'appliquent ensuite)
  --dump-params      affiche les paramètres effectifs en JSON et quitte
  --out DOSSIER      enregistre le run (sauvegarde + historique) dans DOSSIER
  --resume DOSSIER   reprend un run enregistré jusqu'à --ticks
  --save-every N     intervalle entre deux sauvegardes, en ticks (défaut : 5000)
  --sample-every N   intervalle entre deux échantillons d'historique (défaut : 100)
  -h, --help         affiche cette aide
";

struct RunOptions {
    dump_params: bool,
    seed: u64,
    ticks: u64,
    report_every: u64,
    params: SimParams,
    out: Option<PathBuf>,
    resume: Option<PathBuf>,
    save_every: u64,
    sample_every: u32,
}

fn parse_run(args: &[String]) -> Result<Option<RunOptions>, String> {
    let mut opts = RunOptions {
        dump_params: false,
        seed: 1,
        ticks: 5000,
        report_every: 250,
        params: SimParams::default(),
        out: None,
        resume: None,
        save_every: 5000,
        sample_every: 100,
    };
    // Le fichier de paramètres est lu en premier pour que les autres options le complètent.
    if let Some(pos) = args.iter().position(|a| a == "--params") {
        let path = args
            .get(pos + 1)
            .ok_or_else(|| "--params attend un chemin".to_string())?;
        let text = std::fs::read_to_string(path).map_err(|e| format!("lecture de {path} : {e}"))?;
        opts.params = serde_json::from_str(&text)
            .map_err(|e| format!("paramètres invalides ({path}) : {e}"))?;
    }
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut text = |name: &str| -> Result<String, String> {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} attend une valeur"))
        };
        let num = |name: &str, v: String| -> Result<u64, String> {
            v.parse::<u64>()
                .map_err(|_| format!("{name} : « {v} » n'est pas un entier positif"))
        };
        let small = |name: &str, v: u64| -> Result<u32, String> {
            u32::try_from(v).map_err(|_| format!("{name} : valeur trop grande"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--seed" => opts.seed = num(arg, text(arg)?)?,
            "--ticks" => opts.ticks = num(arg, text(arg)?)?,
            "--report-every" => opts.report_every = num(arg, text(arg)?)?.max(1),
            "--width" => opts.params.world.width = small(arg, num(arg, text(arg)?)?)?,
            "--height" => opts.params.world.height = small(arg, num(arg, text(arg)?)?)?,
            "--no-wrap" => opts.params.world.wrap_x = false,
            "--climate" => {
                opts.params.climate.mode = match text(arg)?.as_str() {
                    "fixed" => ClimateMode::Fixed,
                    "seasonal" => ClimateMode::Seasonal,
                    "drift" => ClimateMode::Drift,
                    other => return Err(format!("--climate : mode inconnu « {other} »")),
                };
            }
            "--initial" => opts.params.creatures.initial_count = small(arg, num(arg, text(arg)?)?)?,
            "--max-pop" => {
                opts.params.creatures.max_population = small(arg, num(arg, text(arg)?)?)?
            }
            "--params" => {
                text(arg)?;
            }
            "--dump-params" => opts.dump_params = true,
            "--out" => opts.out = Some(PathBuf::from(text(arg)?)),
            "--resume" => opts.resume = Some(PathBuf::from(text(arg)?)),
            "--save-every" => opts.save_every = num(arg, text(arg)?)?.max(1),
            "--sample-every" => {
                opts.sample_every = small(arg, num(arg, text(arg)?)?.max(1))?;
            }
            other => return Err(format!("option inconnue : {other}")),
        }
    }
    if opts.out.is_some() && opts.resume.is_some() {
        return Err("--out et --resume sont incompatibles".into());
    }
    Ok(Some(opts))
}

fn print_planet(world: &World) {
    let planet = world.planet();
    let n = planet.len();
    println!(
        "Planète {}×{} ({} hexagones, bouclage {}), terre : {:.0} %",
        planet.grid.width(),
        planet.grid.height(),
        n,
        if planet.grid.wrap_x() { "oui" } else { "non" },
        100.0 * planet.land_count() as f64 / n as f64
    );
    let mut counts = [0usize; Biome::ALL.len()];
    for b in &planet.biome {
        counts[*b as usize] += 1;
    }
    let parts: Vec<String> = Biome::ALL
        .iter()
        .filter(|b| counts[**b as usize] > 0)
        .map(|b| {
            format!(
                "{} {:.0} %",
                b.name(),
                100.0 * counts[*b as usize] as f64 / n as f64
            )
        })
        .collect();
    println!("Biomes : {}", parts.join(", "));
    println!();
}

fn print_header() {
    println!("Colonnes : herb/omni/carn = effectifs par régime ; esp = espèces vivantes ;");
    println!("naissances et morts (faim, prédation, vieillesse) sur l'intervalle ;");
    println!("bio% = biomasse / capacité ; T°C = température moyenne des terres ;");
    println!("traits en valeurs physiques (moyenne ± écart-type).");
    print!(
        "{:>8} {:>6} {:>6} {:>5} {:>5} {:>4} {:>7} {:>7} {:>7} {:>6} {:>5} {:>6}",
        "tick",
        "pop",
        "herb",
        "omni",
        "carn",
        "esp",
        "naiss.",
        "faim",
        "préd.",
        "vieil.",
        "bio%",
        "T°C"
    );
    for t in Trait::ALL {
        print!(" {:>12}", t.name());
    }
    println!();
}

fn print_row(s: &Stats, prev: &Stats) {
    let d = |a: u64, b: u64| a.saturating_sub(b);
    print!(
        "{:>8} {:>6} {:>6} {:>5} {:>5} {:>4} {:>7} {:>7} {:>7} {:>6} {:>5.1} {:>6.1}",
        s.tick,
        s.population,
        s.herbivores,
        s.omnivores,
        s.carnivores,
        s.species_alive,
        d(s.counters.births, prev.counters.births),
        d(
            s.counters.deaths_starvation,
            prev.counters.deaths_starvation
        ),
        d(s.counters.deaths_predation, prev.counters.deaths_predation),
        d(s.counters.deaths_old_age, prev.counters.deaths_old_age),
        100.0 * s.biomass / s.biomass_capacity.max(1e-12),
        s.mean_land_temperature,
    );
    for t in Trait::ALL {
        let ts = s.trait_summary(t);
        print!(" {:>6.2}±{:<5.2}", ts.mean, ts.std);
    }
    println!();
}

fn run(opts: RunOptions) -> Result<(), String> {
    if opts.dump_params {
        println!("{}", serde_json::to_string_pretty(&opts.params).unwrap());
        return Ok(());
    }
    let (mut world, mut dir) = if let Some(path) = &opts.resume {
        let (dir, world) =
            RunDir::open(path).map_err(|e| format!("ouverture de {} : {e}", path.display()))?;
        println!("Reprise de {} au tick {}", path.display(), world.tick());
        (world, Some(dir))
    } else {
        let world = World::new(opts.seed, opts.params).map_err(|e| e.to_string())?;
        let dir = match &opts.out {
            Some(path) => {
                let settings = RecordSettings {
                    interval: opts.sample_every,
                    ..RecordSettings::default()
                };
                Some(
                    RunDir::create(path, &world, settings)
                        .map_err(|e| format!("création de {} : {e}", path.display()))?,
                )
            }
            None => None,
        };
        (world, dir)
    };

    println!("Graine {}, jusqu'au tick {}", world.seed(), opts.ticks);
    print_planet(&world);
    print_header();
    let start = Instant::now();
    let start_tick = world.tick();
    let mut prev = Stats::collect(&world);
    print_row(&prev, &prev);
    let io = |e: std::io::Error| format!("écriture du run : {e}");
    while world.tick() < opts.ticks {
        world.step();
        if let Some(dir) = dir.as_mut() {
            dir.after_step(&world).map_err(io)?;
            if world.tick().is_multiple_of(opts.save_every) {
                dir.checkpoint(&world).map_err(io)?;
            }
        }
        if world.tick().is_multiple_of(opts.report_every) || world.tick() == opts.ticks {
            let s = Stats::collect(&world);
            print_row(&s, &prev);
            prev = s;
        }
        if world.creatures().is_empty() {
            println!("Extinction au tick {}.", world.tick());
            break;
        }
    }
    if let Some(dir) = dir.as_mut() {
        dir.checkpoint(&world).map_err(io)?;
        println!("Run enregistré dans {}", dir.path().display());
    }
    let elapsed = start.elapsed().as_secs_f64();
    let done = world.tick() - start_tick;
    println!();
    println!(
        "Terminé : {} ticks en {:.2} s ({:.0} ticks/s). Hash de l'état : {:016x}",
        done,
        elapsed,
        done as f64 / elapsed.max(1e-9),
        world.state_hash()
    );
    Ok(())
}

fn export_run(args: &[String]) -> Result<(), String> {
    let dir = args.first().ok_or("export attend un dossier de run")?;
    let dir = Path::new(dir);
    let out = match args.get(1).map(String::as_str) {
        Some("--to") => PathBuf::from(args.get(2).ok_or("--to attend un dossier")?),
        Some(other) => return Err(format!("option inconnue : {other}")),
        None => dir.join("export"),
    };
    let h = load_history(dir).map_err(|e| format!("lecture de l'historique : {e}"))?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let end = h.samples.last().map_or(0, |s| s.tick);
    let files = [
        ("global.csv", export::global_csv(&h)),
        ("species_series.csv", export::species_series_csv(&h)),
        ("trait_histograms.csv", export::trait_histograms_csv(&h)),
        ("species_tree.csv", export::species_tree_csv(&h.species)),
        ("events.csv", export::events_csv(&h.species)),
        ("tree.nwk", export::newick(&h.species, end)),
    ];
    for (name, content) in files {
        let path = out.join(name);
        std::fs::write(&path, content).map_err(|e| format!("{} : {e}", path.display()))?;
        println!("{}", path.display());
    }
    Ok(())
}

fn info(args: &[String]) -> Result<(), String> {
    let dir = Path::new(args.first().ok_or("info attend un dossier de run")?);
    let h = load_history(dir).map_err(|e| format!("lecture de l'historique : {e}"))?;
    let first = h.samples.first().map_or(0, |s| s.tick);
    let last = h.samples.last();
    println!("Graine : {}", h.seed);
    println!(
        "Carte : {}×{}, climat {:?}",
        h.params.world.width, h.params.world.height, h.params.climate.mode
    );
    println!(
        "Échantillons : {} (ticks {} à {}), cartes : {}",
        h.samples.len(),
        first,
        last.map_or(0, |s| s.tick),
        h.maps.len()
    );
    if let Some(s) = last {
        println!(
            "Dernier état : {} individus ({} herbivores, {} omnivores, {} carnivores)",
            s.population, s.herbivores, s.omnivores, s.carnivores
        );
    }
    let all = h.species.all();
    let alive = all.iter().filter(|s| s.is_alive()).count();
    println!(
        "Espèces : {} apparues, {} vivantes, {} éteintes",
        all.len(),
        alive,
        all.len() - alive
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("export") => export_run(&args[1..]),
        Some("info") => info(&args[1..]),
        Some("run") => match parse_run(&args[1..]) {
            Ok(Some(o)) => run(o),
            Ok(None) => {
                print!("{USAGE}");
                Ok(())
            }
            Err(e) => Err(format!("{e}\n\n{USAGE}")),
        },
        _ => match parse_run(&args) {
            Ok(Some(o)) => run(o),
            Ok(None) => {
                print!("{USAGE}");
                Ok(())
            }
            Err(e) => Err(format!("{e}\n\n{USAGE}")),
        },
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("erreur : {e}");
            ExitCode::FAILURE
        }
    }
}
