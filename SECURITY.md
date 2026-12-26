# Sécurité

Pour signaler une faille, utilise « Report a vulnerability » dans l'onglet Security du dépôt plutôt qu'un ticket public.

- Prisme fonctionne sans droits administrateur et n'installe aucun pilote.
- Il n'ouvre aucun port. Sa seule connexion possible va vers OpenRGB, sur ce PC (`127.0.0.1:6742`), si tu actives l'option.
- Les effets de frappe utilisent la position des touches, gardée 4 secondes en mémoire, jamais écrite sur le disque.
- Un script de profil ne peut que calculer des couleurs : il n'a accès ni aux fichiers, ni au réseau, ni aux programmes.
