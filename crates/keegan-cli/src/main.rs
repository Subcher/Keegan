//! `keegan` : lance un run en ligne de commande et affiche des statistiques périodiques.

use std::process::ExitCode;
use std::time::Instant;

use keegan_core::biome::Biome;
use keegan_core::genome::Trait;
use keegan_core::{SimParams, StateHash, Stats, World};

const USAGE: &str = "\
Usage : keegan [options]

Options :
  --seed N           graine du run (défaut : 1)
  --ticks N          nombre de ticks à simuler (défaut : 5000)
  --report-every N   intervalle entre deux lignes de statistiques (défaut : 250)
  --width N          largeur de la carte en hexagones (défaut : 128)
  --height N         hauteur de la carte en hexagones (défaut : 80)
  --no-wrap          désactive le bouclage horizontal
  --initial N        nombre de créatures initiales (défaut : 400)
  --max-pop N        plafond de population (défaut : 20000)
  -h, --help         affiche cette aide
";

struct Options {
    seed: u64,
    ticks: u64,
    report_every: u64,
    params: SimParams,
}

fn parse_args(args: &[String]) -> Result<Option<Options>, String> {
    let mut opts = Options {
        seed: 1,
        ticks: 5000,
        report_every: 250,
        params: SimParams::default(),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| -> Result<u64, String> {
            let v = it
                .next()
                .ok_or_else(|| format!("{name} attend une valeur"))?;
            v.parse::<u64>()
                .map_err(|_| format!("{name} : « {v} » n'est pas un entier positif"))
        };
        let to_u32 = |v: u64, name: &str| -> Result<u32, String> {
            u32::try_from(v).map_err(|_| format!("{name} : valeur trop grande"))
        };
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--seed" => opts.seed = value("--seed")?,
            "--ticks" => opts.ticks = value("--ticks")?,
            "--report-every" => opts.report_every = value("--report-every")?.max(1),
            "--width" => opts.params.world.width = to_u32(value("--width")?, "--width")?,
            "--height" => opts.params.world.height = to_u32(value("--height")?, "--height")?,
            "--no-wrap" => opts.params.world.wrap_x = false,
            "--initial" => {
                opts.params.creatures.initial_count = to_u32(value("--initial")?, "--initial")?
            }
            "--max-pop" => {
                opts.params.creatures.max_population = to_u32(value("--max-pop")?, "--max-pop")?
            }
            other => return Err(format!("option inconnue : {other}")),
        }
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
    print!(
        "{:>8} {:>7} {:>8} {:>8} {:>8} {:>6} {:>6}",
        "tick", "pop", "naiss.", "faim", "vieil.", "bio%", "éner%"
    );
    for t in Trait::ALL {
        print!(" {:>13}", t.name());
    }
    println!();
}

fn print_row(s: &Stats, prev: &Stats) {
    print!(
        "{:>8} {:>7} {:>8} {:>8} {:>8} {:>6.1} {:>6.1}",
        s.tick,
        s.population,
        s.counters.births - prev.counters.births,
        s.counters.deaths_starvation - prev.counters.deaths_starvation,
        s.counters.deaths_old_age - prev.counters.deaths_old_age,
        100.0 * s.biomass / s.biomass_capacity.max(1e-12),
        100.0 * s.mean_energy_fraction,
    );
    for t in Trait::ALL {
        let ts = s.trait_summary(t);
        print!(" {:>7.2}±{:<5.2}", ts.mean, ts.std);
    }
    println!();
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opts = match parse_args(&args) {
        Ok(Some(o)) => o,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            eprintln!("erreur : {e}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };

    let mut world = match World::new(opts.seed, opts.params) {
        Ok(w) => w,
        Err(e) => {
            eprintln!("erreur : {e}");
            return ExitCode::FAILURE;
        }
    };

    println!("Graine {}, {} ticks", opts.seed, opts.ticks);
    print_planet(&world);
    println!("Colonnes : naissances et morts sur l'intervalle ; bio% = biomasse / capacité ;");
    println!(
        "éner% = énergie moyenne / réserve ; traits en valeurs physiques (moyenne ± écart-type)."
    );
    print_header();
    let start = Instant::now();
    let mut prev = Stats::collect(&world);
    print_row(&prev, &prev);
    while world.tick() < opts.ticks {
        let n = opts.report_every.min(opts.ticks - world.tick());
        world.run(n);
        let s = Stats::collect(&world);
        print_row(&s, &prev);
        prev = s;
        if world.creatures().is_empty() {
            println!("Extinction au tick {}.", world.tick());
            break;
        }
    }
    let elapsed = start.elapsed().as_secs_f64();
    println!();
    println!(
        "Terminé : {} ticks en {:.2} s ({:.0} ticks/s). Hash de l'état : {:016x}",
        world.tick(),
        elapsed,
        world.tick() as f64 / elapsed.max(1e-9),
        world.state_hash()
    );
    ExitCode::SUCCESS
}
