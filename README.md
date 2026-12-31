<div align="center">

<img src="assets/logo.png" width="96" alt="">

# Prisme

**Français** | [English](README.en.md)

**Tout ton RGB, dans un logiciel qui ne consomme presque rien.**

Windows 10 et 11, écrit en Rust, libre et gratuit. Sans compte, sans pub, sans télémétrie.

![La fenêtre de Prisme](docs/interface.png)

</div>

> **Version 1.0.** Le clavier Wooting 80HE, la carte mère Gigabyte B550M AORUS ELITE et l'écran TRYX PANORAMA sont vérifiés sur du vrai matériel. Pour le reste, le [tableau du matériel](#matériel) dit ce qui a été essayé et ce qui ne l'a pas encore été.

## Ce que ça consomme

Le moteur est le seul programme qui reste ouvert. L'interface se ferme complètement quand tu n'en as pas besoin. Un second petit programme ne tourne que si tu actives un écran.

| Profil actif | Processeur | Mémoire privée |
|---|---|---|
| Couleur fixe | 0,000 % | 2,2 Mo |
| Arc-en-ciel animé, 30 images/s | 0,03 % | 2,3 Mo |

Mesuré sur 20 secondes, interface fermée, sur un Ryzen 7 5700X avec un clavier et une carte mère. Le pourcentage porte sur le processeur entier, comme dans le Gestionnaire des tâches. La mémoire peut monter à une dizaine de Mo selon les effets utilisés.

Tu n'as pas à me croire : Prisme affiche son propre coût en direct, en bas à gauche.

## Ce que ça fait

- **44 effets** à empiler en calques, avec 8 modes de mélange : vagues, feu, aurore, galaxie, feux d'artifice, pluie, spectre audio, ambiance écran, ondes de frappe...
- **Tout est réglable** : 20 palettes prêtes ou les tiennes, vitesse, échelle, angle, centre, zones éclairées.
- **Touche par touche** : peins chaque touche ou LED, ou donne à un appareil un effet rien que pour lui.
- **Réactif** au son, à l'écran, aux touches, au processeur, à la carte graphique et à sa température.
- **Scripts** pour créer tes propres effets en quelques lignes.
- **Une scène** où tu places chaque appareil comme sur ton bureau : les effets traversent tout ton setup.
- **Un profil par jeu ou par application**, activé tout seul.
- **Aperçus animés** : chaque effet se montre en mouvement avant que tu le choisisses, et tout s'annule avec Ctrl+Z.
- **Écrans** : watercooling à écran, petit écran USB ou clavier à écran, avec tes images, tes vidéos, l'heure et les mesures du PC.
- **Cinq langues** : français, anglais, espagnol, allemand et portugais.
- **Partage** : un profil se copie et se colle, en texte.

![La galerie : chaque effet y est montré en mouvement](docs/effets.png)

## Installer

Télécharge l'installateur dans [Releases](../../releases/latest), ou l'archive portable. Aucun droit administrateur n'est demandé. Prisme suit la langue de Windows ; tu peux en changer dans Réglages, « Affichage ».

> Windows peut afficher « Windows a protégé votre ordinateur », car les fichiers ne sont pas signés (un certificat est payant). Vérifie que ton fichier vient bien d'ici, compare son empreinte avec `SHA256SUMS.txt`, puis clique sur « Informations complémentaires » et « Exécuter quand même ». Tu peux aussi [compiler toi-même](CONTRIBUTING.md).

**Mettre à jour** : Réglages, « Chercher une mise à jour ». Avec l'archive portable, quitte Prisme puis remplace les fichiers.

**Désinstaller** : Paramètres de Windows, Applications, Prisme. Il te demande s'il faut aussi effacer tes profils, rangés dans `%APPDATA%\Prisme`.

## Matériel

| Appareil | Comment | Testé sur du vrai matériel |
|---|---|---|
| Wooting 80HE | Direct, touche par touche | Oui |
| YUNZII AL80, branché en USB | Direct. Une couleur pour tout le clavier ; touche par touche avec le micrologiciel Vial de la communauté | Non, seulement avec un clavier simulé |
| Cartes mères Gigabyte à contrôleur ITE 5702 | Direct : D_LED1, D_LED2, LED_C1, LED_C2, LED_CPU | Oui, B550M AORUS ELITE |
| Watercoolings AORUS WATERFORCE X et X II, en USB | Direct. Une couleur pour tous les ventilateurs ; l'écran de la pompe ne change pas | Non, seulement avec un appareil simulé |
| RAM AORUS DDR4 | Par OpenRGB, avec PawnIO et les droits administrateur. La DDR5 n'est pas encore connue d'OpenRGB | Non |
| Tout ce que gère [OpenRGB](https://openrgb.org) : autres cartes mères (MSI, ASUS, ASRock...), cartes graphiques, mémoire, ventilateurs, souris, autres claviers | Par OpenRGB, que Prisme installe et lance lui-même | Avec OpenRGB 1.1 et ses appareils simulés seulement |

### Écrans

| Écran | Testé sur du vrai matériel |
|---|---|
| TRYX PANORAMA 240 | Oui : connexion et affichage. Même protocole que [TRYX-Control](https://github.com/SOGA05/TRYX-Control), qui a servi de base |
| Watercooling Thermalright, Lian Li et Corsair à écran, ventilateurs Lian Li à écran, petits écrans USB Turing et compatibles | Pas encore par Prisme. Pilotes repris de [Cryo](https://github.com/finshgame3d-ship-it/cryo) |
| Écran du clavier YUNZII AL80, en USB : horloge, image, GIF ou mesures toutes les 5 minutes | Non, seulement avec un écran simulé |
| NZXT Kraken | Reconnu, mais pas piloté |

Les vidéos, et tout envoi vers un écran TRYX, demandent [ffmpeg](https://ffmpeg.org). Les images et les GIF s'affichent sans lui sur les autres écrans. Ferme le logiciel de la marque avant d'activer un écran.

### OpenRGB

Page Appareils, carte « Autres appareils (OpenRGB) » : clique sur « Installer OpenRGB ». Prisme télécharge la version 1.1 officielle, vérifie son empreinte, puis la lance sans fenêtre et l'arrête avec lui. Si OpenRGB est déjà ouvert avec son serveur démarré, Prisme s'y connecte.

- La mémoire et certaines cartes mères demandent en plus [PawnIO](https://pawnio.eu) et OpenRGB lancé en administrateur. Prisme n'installe aucun pilote : cette étape reste à toi.
- OpenRGB ne connaît pas tous les modèles.
- Il a sa propre consommation, qui s'ajoute à celle de Prisme.

### Watercooling AORUS

Garde GIGABYTE Control Center ouvert : la pompe et les ventilateurs suivent la température qu'il envoie, et gardent la dernière reçue. Mets-y l'éclairage en couleur fixe. Prisme ne ferme jamais ce logiciel quand un WATERFORCE est branché, et n'envoie que des commandes d'éclairage.

### Autres logiciels RGB

Deux logiciels sur les mêmes LED se gênent, et des appareils peuvent rester introuvables. Au lancement, Prisme propose de fermer ceux qu'il connaît. Il ne désinstalle rien et ne change pas leur démarrage automatique. Ce choix est dans Réglages.

### Quelque chose ne marche pas ?

- **Un appareil manque** : ouvre « Un appareil manque ? », en bas de la page Appareils. Prisme y explique quoi faire selon ton cas.
- **Un clavier Wooting reste noir** : débranche-le et rebranche-le.
- **Autre chose** : Réglages, « Signaler un problème », puis colle le résumé dans [un ticket](../../issues). Un appareil « non testé » qui marche chez toi m'intéresse autant : c'est comme ça que ce tableau grandit.

## Écrire un effet

La dernière ligne donne la couleur, calculée pour chaque LED :

    d = length(x - cx, y - cy);
    wave = 0.5 + 0.5 * sin(d * 20 - t * 4);
    hsv(d + t * 0.1, 1, wave)

`x` et `y` sont la position de la LED, `t` le temps, `bass` les basses, `key` la frappe. La liste complète est dans l'interface : calque « Script », « Aide du langage ».

## Vie privée et sécurité

- Internet ne sert que si tu le demandes, et seulement vers GitHub : « Installer OpenRGB » et « Chercher une mise à jour ». La recherche à chaque ouverture de la fenêtre est désactivée au départ. Ensuite, Prisme ne parle à OpenRGB que sur ton propre PC.
- « Signaler un problème » prépare un texte que tu lis et copies toi-même : rien n'est envoyé.
- Le son, l'écran et le clavier ne sont lus que si le profil actif s'en sert.
- Les effets de frappe utilisent la position des touches, gardée 4 secondes en mémoire et jamais enregistrée.
- Les pilotes de LED n'écrivent rien dans la mémoire permanente de tes appareils. Un écran TRYX range tes médias dans la sienne, car il fonctionne ainsi : Prisme n'y efface rien et ne touche jamais au micrologiciel.
- Ni pilote noyau, ni droits administrateur.

## Contribuer

Bugs, idées, profils et nouveaux appareils : tout est expliqué dans [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence et remerciements

[GPL-3.0 ou ultérieure](LICENSE). Les bibliothèques utilisées sont listées dans [LICENCES-TIERCES.txt](LICENCES-TIERCES.txt).

Le protocole des WATERFORCE vient aussi de [aorus-waterforce-linux](https://github.com/aynmen/aorus-waterforce-linux) et [waterforce-openrgb](https://github.com/Rootsap/waterforce-openrgb) (MIT).

Merci à [OpenRGB](https://openrgb.org) (GPL-2.0 ou ultérieure) et au [SDK de Wooting](https://github.com/WootingKb/wooting-rgb-sdk) (MPL-2.0), dont le code a permis de comprendre les protocoles. Les pilotes des écrans viennent de [Cryo](https://github.com/finshgame3d-ship-it/cryo) (GPL-3.0 ou ultérieure), et les numéros de champs des écrans TRYX de [Tryx-Linux-GUI](https://github.com/DXVSI/Tryx-Linux-GUI) (MIT). Les commandes et la carte des LED de l'AL80 viennent de [al80-lcd](https://github.com/snackdriven/al80-lcd) (MIT), [QMK](https://github.com/qmk/qmk_firmware) et [vial-qmk](https://github.com/vial-kb/vial-qmk) (GPL-2.0 ou ultérieure). La liste des logiciels RGB à surveiller doit beaucoup à [Hypercolor](https://github.com/hyperb1iss/hypercolor) (Apache-2.0) et [Tune Center](https://github.com/Atimaniac/tune-center) (GPL-3.0). Prisme n'est affilié ni à eux, ni à Gigabyte, ni aux fabricants d'écrans.
