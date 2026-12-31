# Sécurité

Pour signaler une faille, utilise « Report a vulnerability » dans l'onglet Security du dépôt plutôt qu'un ticket public.

- Prisme fonctionne sans droits administrateur et n'installe aucun pilote.
- Il n'ouvre aucun port. Il parle à OpenRGB sur ce PC (`127.0.0.1:6742`) si tu actives l'option, et à GitHub si tu cherches une mise à jour ou installes OpenRGB.
- Les effets de frappe utilisent la position des touches, gardée 4 secondes en mémoire, jamais écrite sur le disque.
- OpenRGB n'est téléchargé que sur un clic, en HTTPS, et n'est installé que si son empreinte SHA-256 est celle inscrite dans `src/server.rs`. Une mise à jour de Prisme n'est lancée que si son empreinte est celle annoncée par GitHub.
- Un script de profil ne peut que calculer des couleurs : il n'a accès ni aux fichiers, ni au réseau, ni aux programmes.
