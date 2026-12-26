# cryo-core

Pilotes d'écrans repris de [Cryo](https://github.com/finshgame3d-ship-it/cryo),
version 0.3.0, commit `572c906693625e9cf278270cf2aef805866f0902`,
sous licence GPL-3.0-or-later (voir `LICENSE`).

Cryo s'appuie lui-même sur thermalright-trcc-linux, thermalright-lcd-control,
lian-li-linux, OpenLinkHub, turing-smart-screen-python et liquidctl.
L'en-tête de chaque fichier cite sa source.

Modifications faites pour Prisme le 26 décembre 2026 :

- seuls les pilotes d'écrans sont gardés ; claviers VIA, éclairage Corsair,
  détection des conflits, faux écran et ancien pilote « type 2 » sont retirés ;
- les options de compilation sont retirées, le code matériel est toujours présent ;
- les messages d'erreur ne nomment plus Cryo.
