# Keegan

Simulation d'écologie évolutive : des espèces émergent et évoluent sur une
planète hexagonale générée. Le calcul est local et strictement déterministe
(même graine + mêmes paramètres = même histoire, sur tous les OS).

Le plan de développement de référence est dans [PLAN.md](PLAN.md).

## Organisation

- `crates/keegan-core` : moteur de simulation (bibliothèque, sans dépendance graphique).
- `crates/keegan-cli` : exécutable `keegan` qui lance un run et affiche des statistiques.
- `app/` : application Tauri (à partir de l'étape 4).

## Compiler et tester

La version de Rust est épinglée dans `rust-toolchain.toml`.

```bash
cargo test --workspace
```

```bash
cargo clippy --workspace --all-targets -- -D warnings
```
