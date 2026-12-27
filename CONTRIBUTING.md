# Contribuer à Prisme

Merci ! Les rapports de bugs, les profils et les nouveaux appareils sont tous bienvenus.

## Compiler

Il faut Windows 10 ou 11 et [Rust](https://rustup.rs) (chaîne MSVC).

    cargo test
    cargo build --profile rapide      # itérations
    cargo build --release             # version finale
    .\install.ps1                     # compile et installe pour l'utilisateur courant

Avant de proposer une modification : `cargo clippy --workspace --all-targets -- -D warnings` et `cargo test --workspace` doivent passer.

## La règle du projet

Le moteur tourne en permanence, donc **son coût compte autant que ses fonctions**. Mesure avant et après :

    prisme-probe bench <pid de prisme.exe>

Une source (son, écran, capteurs, clavier) n'est lue que si le profil actif en a besoin. Voir `Needs` dans `src/render.rs`.

## Se repérer

| Fichier | Rôle |
|---|---|
| `src/model.rs` | Configuration, effets, zones, préréglages |
| `src/layout.rs` | Position de chaque LED sur la scène |
| `src/render.rs` | Empile les calques et calcule les couleurs |
| `src/expr.rs` | Langage des scripts |
| `src/devices.rs` | Pilotes directs et fils d'envoi |
| `src/al80.rs` | Clavier YUNZII AL80 |
| `src/waterforce.rs` | Watercoolings AORUS WATERFORCE |
| `src/ram.rs` | Reconnaît les barrettes de mémoire |
| `src/openrgb.rs` | Pont vers OpenRGB |
| `src/server.rs` | Installe, lance et arrête OpenRGB |
| `src/rivals.rs` | Repère et ferme les autres logiciels RGB |
| `src/inputs.rs` | Son, écran, capteurs |
| `src/ipc.rs` | Échanges entre le moteur et l'interface |
| `src/screens/` | Écrans : détection, dessin, médias, pilotes et reprise après un débranchement |
| `crates/cryo-core/` | Pilotes d'écrans repris de Cryo |
| `src/bin/prisme-ecrans.rs` | Programme des écrans, lancé par le moteur si l'un d'eux est activé |
| `src/bin/prisme.rs` | Moteur, zone de notification |
| `src/bin/prisme-ui/main.rs` | Interface : fenêtre, annulation, échanges avec le moteur |
| `src/bin/prisme-ui/stage.rs` | La scène et ses halos |
| `src/bin/prisme-ui/panels.rs` | Profils, calques, réglages, galerie |
| `src/bin/prisme-ui/own.rs` | Personnaliser un appareil, LED par LED |
| `src/bin/prisme-ui/helpers.rs` | Fenêtre des autres logiciels, carte OpenRGB |
| `src/bin/prisme-ui/screens.rs` | Onglet « Écrans » |
| `src/bin/prisme-ui/widgets.rs`, `theme.rs` | Composants, couleurs, animations |
| `src/bin/prisme-ui/preview.rs` | Aperçus animés |
| `src/bin/prisme-ui/tests.rs` | Tests de l'interface, dont des gestes au hasard |
| `src/bin/prisme-probe.rs` | Diagnostic et mesures |

## Ajouter un appareil

La plupart fonctionnent déjà par OpenRGB. Un pilote direct évite de devoir laisser OpenRGB ouvert.

1. Implémente `Driver` dans `src/devices.rs` : `open` trouve l'appareil, `send` envoie une image, `release` rend la main.
2. Déclare ses zones dans `ZONES` et leur place par défaut dans `default_zone` (`src/model.rs`).
3. Répartis ses couleurs dans `split`, et complète `detected`.
4. Ajoute un test sur les octets envoyés, comme `paquet_clavier`.

**N'écris jamais dans la mémoire flash d'un appareil** : elle s'use, et une erreur peut le rendre inutilisable.
Indique dans ta proposition le modèle exact sur lequel tu as vu les LED s'allumer.

## Tester

- `cargo test` couvre le moteur et l'interface, sans matériel. Une commande sans nom lisible par un lecteur d'écran fait échouer les tests.
- `PRISME_CAPTURES=<dossier> cargo test --bin prisme-ui captures` dessine l'onglet « Écrans » en PNG, sans ouvrir de fenêtre.
- `PRISME_ESPACE=Essai` avant `prisme-ui` ouvre une fenêtre à part, sans moteur ni LED.
- `prisme-probe` liste le matériel vu par Prisme.
- `prisme-probe test` affiche rouge, vert puis bleu.
- `prisme-probe openrgb test` envoie des couleurs à OpenRGB puis les relit.
- `prisme-probe e2e` vérifie le moteur en marche. Il change l'éclairage quelques secondes, puis remet ta configuration.

## Traduire

Tous les textes sont dans `src/lang.rs` : une ligne par texte, le français d'abord. Un texte affiché avec `tr("…")` et absent du tableau reste en français ; le test `tout_est_traduit` le signale. Pour corriger une traduction, modifie sa ligne. Pour ajouter une langue, ajoute une colonne et un choix dans `Lang` (`src/model.rs`).

À chaque version, décris les nouveautés en tête de `NEWS` (`src/bin/prisme-ui/welcome.rs`) : Prisme les montre une fois après la mise à jour. Un test échoue si la version en cours n'y est pas.
