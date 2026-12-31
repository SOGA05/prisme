# Historique

## 1.0.0

Pas de nouveauté : tout le code a été relu, et voici ce qui est corrigé.

**Éclairage**

- Si l'éclairage est coupé quand Prisme démarre, les LED s'éteignent vraiment. Avant, elles gardaient leur couleur d'usine.
- Carte mère Gigabyte : une couleur fixe changée par un autre logiciel est rétablie en quelques secondes.
- OpenRGB : le nombre de LED de chaque prise est gardé. Si OpenRGB l'oublie, Prisme le lui redonne.
- Écrans : une image rangée sur un disque pas encore prêt au démarrage s'affiche dès qu'elle est disponible.

**Réglages**

- Une coupure de courant ne peut plus laisser un fichier de réglages vide, et Prisme en garde une copie saine.
- Une seule valeur illisible ne fait plus repartir tous les réglages à zéro.
- Un profil partagé garde les réglages propres à chaque appareil.

**Fenêtre et Windows**

- L'icône près de l'horloge apparaît même si Windows est lent à ouvrir la session, et son menu est net sur un écran agrandi.
- La fenêtre peut descendre à 900 × 520 : elle tient sur un portable au texte agrandi.
- Nombres à virgule selon la langue, touches de l'AL80 dans la langue de Prisme.
- Si la carte graphique empêche la fenêtre de s'ouvrir, un message le dit.
- « Prisme » s'affiche comme il faut dans le Gestionnaire des tâches.

**Mises à jour**

- Prisme ne propose que des versions stables.
- L'installateur ferme aussi la fenêtre quand le moteur est arrêté, et ne peut plus viser un dossier nommé « Prisme ».
- Une mise à jour qui n'aboutit pas est signalée, au lieu de rester « en cours ».

## 0.11.0, candidate pour la 1.0

- Plus aucune nouveauté d'ici la 1.0 : seulement des corrections.
- La carte du clavier YUNZII AL80 précise, elle aussi, qu'il est à l'essai.
- Images du README refaites avec la nouvelle interface.

## 0.10.0

- **Tour de lumière à l'allumage** : au démarrage de Prisme, au réveil du PC et quand on rallume l'éclairage, une lumière fait le tour de toutes les LED, puis laisse place au profil. Réglages, « À l'allumage du PC » pour le couper ou le revoir.
- **Profil ou couleur fixe de départ** : choisis ce qui s'affiche après le tour, ou garde le dernier profil utilisé.

## 0.9.0

- **Dix effets de plus**, 44 au total : Prisme, Tourbillon, Kaléidoscope, Galaxie, Lampe à lave, Battement de cœur, Double hélice, Feux d'artifice, Lucioles et Gyrophare. La galerie les range mieux.
- **Vingt palettes** au lieu de huit, et un bouton qui en invente une à chaque clic.
- **Visite guidée** au premier lancement : cinq étapes, à passer ou à revoir depuis Réglages.
- **Quoi de neuf** : après une mise à jour, Prisme montre une fois ce qui a changé, sans se connecter à Internet.
- **Interface éclairée par tes LED** : les cartes, le menu et les fenêtres prennent les couleurs de ton éclairage. Pages, fenêtres, boutons et vignettes s'animent en douceur ; l'option « Animations de cette fenêtre » coupe tout.

## 0.8.0

- **Watercoolings AORUS WATERFORCE X et X II** : une couleur pour les anneaux des ventilateurs, en direct par USB. À l'essai, sans vrai matériel pour l'instant.
- Prisme ne ferme jamais GIGABYTE Control Center quand un WATERFORCE est branché : ce logiciel envoie la température qui règle la pompe et les ventilateurs.
- **RAM AORUS** : Prisme la repère et explique comment l'allumer par OpenRGB (DDR4 seulement).
- Le résumé de « Signaler un problème » cite aussi la mémoire.

## 0.7.1

- **Vitesse plus facile à régler** : le curseur est progressif. Une vitesse négative ne s'emballe plus au moindre geste.
- Les vitesses très lentes sont mieux respectées.

## 0.7.0

- **Signaler un problème** : un bouton dans Réglages et dans « Un appareil manque ? » prépare un résumé à copier (version, matériel, état), sans ton nom ni tes profils. Rien n'est envoyé.
- **Mises à jour depuis Prisme** : Réglages, « Chercher une mise à jour ». La recherche à chaque ouverture est à activer soi-même. L'installateur est vérifié par son empreinte.
- **Cinq effets de plus**, 34 au total : Cycle de couleurs, Couleurs au hasard, Balayage, Remplissage et Néon.

## 0.6.0

- **Écran du clavier YUNZII AL80** : son horloge mise à l'heure par Prisme, ou ton image, un GIF, une courte vidéo ou les mesures du PC. Pour ménager la mémoire de l'écran, Prisme n'envoie une image que si elle change, et les mesures toutes les 5 minutes au plus.
- **Les moniteurs du PC ne sont plus proposés dans « Écrans »** : Prisme ne peut plus recouvrir un second écran. Un ancien réglage de ce type est retiré tout seul.

## 0.5.0

- **Sept effets de plus** : Météores, Marée lumineuse, Flux lumineux, Reflets d'eau, Empilement, Ressort et Orage. Il y en a maintenant 29.
- **Clavier YUNZII AL80**, branché en USB. Avec son micrologiciel d'origine, il affiche une couleur pour toutes les touches ; avec le micrologiciel Vial de la communauté, chaque touche a la sienne. Prisme n'enregistre rien dans le clavier et lui rend son éclairage en partant.

## 0.4.0

- **OpenRGB sans rien faire** : Prisme l'installe d'un clic, le lance et l'arrête avec lui. Plus besoin d'ouvrir OpenRGB à côté.
- **Autres logiciels RGB** : au lancement, Prisme repère MSI Center, Armoury Crate, iCUE, SignalRGB et les autres, puis propose de les fermer. Ceux qui règlent aussi des ventilateurs ne sont jamais cochés d'office. Le choix se change dans Réglages.
- **Personnaliser un appareil** : peins chaque touche ou chaque LED (fixe, qui respire ou à la frappe), ou donne à l'appareil un effet rien que pour lui.
- Prises ARGB des cartes mères : elles apparaissent même vides, et leur nombre de LED se règle dans Prisme.

## 0.3.3

- Quand aucun appareil n'est reconnu, Prisme explique quoi faire : les cartes mères MSI, ASUS ou ASRock, les cartes graphiques, les souris et le reste passent par OpenRGB.
- Un message prévient si OpenRGB est connecté mais n'annonce aucune LED.

## 0.3.2

- Prisme parle français, anglais, espagnol, allemand et portugais : fenêtre, menu près de l'horloge, messages et installateur. Une nouvelle installation suit la langue de Windows ; le choix se change dans Réglages, Affichage.

## 0.3.1

- Interface réorganisée : un menu à gauche, une page par sujet, et sur chaque page seulement ce qui la concerne.
- Les profils sont de grandes vignettes animées sous ton installation.
- Réglages groupés par cartes, réglettes sur toute la largeur, options avancées repliées.
- Luminosité, extinction, annuler et rétablir toujours en haut de la fenêtre.

## 0.3.0

- Onglet « Écrans » : Prisme détecte les écrans de watercooling, les petits écrans USB et les seconds écrans Windows, puis les règle avec un aperçu fidèle.
- Images, GIF, vidéos, dégradés ou lumières du PC en fond ; heure, date, mesures et textes à placer à la souris.
- TRYX PANORAMA : envoi d'images et de vidéos, choix parmi les médias déjà rangés, luminosité et infos par-dessus.
- Les écrans ont leur propre programme, lancé seulement si l'un d'eux est activé.

## 0.2.0

- Interface refaite : la fenêtre est éclairée par la vraie lumière de tes LED, chaque profil, calque et effet a son aperçu animé, et les calques se réordonnent en les glissant.
- Annuler et rétablir, y compris après une suppression.
- Tout se pilote au clavier, les commandes sont nommées pour les lecteurs d'écran, et les animations se coupent (réglage de Windows ou de Prisme).
- Pont vers OpenRGB : carte graphique, mémoire, ventilateurs, souris et autres claviers. Les effets de frappe fonctionnent aussi sur les claviers OpenRGB.
- Premier lancement : seuls les appareils réellement branchés sont affichés.
- Le coût du moteur (processeur et mémoire) est affiché en direct.
- Après une mise en veille, les appareils sont rouverts et l'éclairage renvoyé. Une couleur fixe pouvait rester perdue sur la carte mère.
- Installateur sans droits administrateur, et exécutables autonomes.

## 0.1.0

Version privée : moteur, interface, 22 effets, scripts, profils par application, Wooting 80HE et Gigabyte ITE 5702.
