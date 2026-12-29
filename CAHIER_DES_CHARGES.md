# Cahier des charges : application de thèmes Windows 95/98 pour XFCE

*Nom de travail : ThemeXFCE. Version 0.1.*

## 1. Contexte et objectif

L'application permet d'importer un thème Windows 95 ou 98 (fichier `.themepack` ou `.theme`), de le prévisualiser, puis de l'appliquer à un environnement XFCE, en totalité ou par catégories. Elle reproduit le fonctionnement de la fenêtre d'origine « Propriétés de l'affichage » : on ouvre un thème, on voit l'aperçu, on coche ce qu'on veut, on applique.

## 2. Périmètre

**Inclus en v1 :**
- lecture de `.themepack`, `.theme`, des dossiers extraits et des archives `.zip` ;
- aperçu graphique ;
- application sélective ;
- restauration de l'état précédent ;
- environnement XFCE 4.18 ou plus récent, sous X11.

**Exclus en v1 :** Wayland, GNOME et KDE, les thèmes Windows XP ou plus récents (`.msstyles`), l'économiseur d'écran, l'édition d'un thème depuis zéro, le multi-moniteur avancé.

## 3. Utilisateurs cibles

Utilisateurs de XFCE qui veulent retrouver l'ambiance Windows 95/98. Application locale, mono-utilisateur, utilisable sans terminal.

## 4. Exigences fonctionnelles

### Import

- **F-01** Ouvrir un fichier par bouton ou par glisser-déposer. Formats acceptés : `.themepack`, `.theme`, dossier, `.zip`.
- **F-02** Extraire un `.themepack` (format CAB) dans un dossier temporaire, supprimé à la fermeture. Le chemin de chaque entrée est contrôlé : aucun fichier ne doit sortir du dossier temporaire (`../`).
- **F-03** Lire le fichier `.theme` (format INI) : sections *Desktop*, *Colors*, *Metrics*, *Cursors*, *Icons*, *Sounds*.
- **F-04** Tolérer les champs manquants ou inconnus. Ils produisent un avertissement affiché à l'utilisateur, jamais un échec.
- **F-05** Résoudre les chemins relatifs sans tenir compte de la casse, car les noms Windows ne correspondent pas toujours à ceux de Linux.
- **F-06** Gérer les encodages Windows (CP1252) des fichiers `.theme`.

### Aperçu

- **F-10** Afficher une scène composée du fond d'écran, d'une fenêtre active et d'une fenêtre inactive (barre de titre, boutons, menu, barre de défilement, zone de texte), d'icônes de bureau et d'une barre des tâches.
- **F-11** Appliquer à la scène les couleurs de la section *Colors*.
- **F-12** Appliquer les polices et les tailles des titres et des menus.
- **F-13** Présenter les icônes et tous les curseurs (aperçu animé pour les `.ani`).
- **F-14** Jouer un son lors d'un clic sur son nom.
- **F-15** L'aperçu n'a aucun effet sur le système.

### Sélection

- **F-20** Proposer des catégories cochables : fond d'écran, apparence des fenêtres (couleurs et métriques), polices, icônes, curseurs, sons. Boutons « tout cocher » et « tout décocher ».
- **F-21** *(souhaitable)* Sélectionner des éléments individuels dans les icônes et les curseurs.
- **F-22** Permettre à l'utilisateur de corriger une correspondance (icône ou son) grâce à une table éditable.

### Application

- **F-30** Le bouton « Appliquer » n'applique que les catégories cochées.
- **F-31** Avant toute modification, créer un instantané de l'état courant : valeurs `xfconf`, thèmes actifs, fichiers qui seront remplacés.
- **F-32** Afficher la progression et un journal détaillé.
- **F-33** Proposer « Restaurer l'état précédent », qui rétablit le dernier instantané.
- **F-34** Appliquer sans redémarrer la session autant que possible. Indiquer clairement ce qui exige une reconnexion (en général, le curseur).
- **F-35** Installer les ressources uniquement dans le dossier personnel de l'utilisateur (`~/.local/share/`, `~/.themes/`, `~/.icons/`).

### Bibliothèque

- **F-40** Gérer un dossier de bibliothèque configurable et afficher une vignette de chaque thème.
- **F-41** Importer un thème dans la bibliothèque par copie.

### Export *(souhaitable)*

- **F-50** Exporter le thème converti en dossier, prêt à être partagé.

## 5. Correspondances Windows vers XFCE

| Élément Windows | Source dans le thème | Cible XFCE | Méthode |
|---|---|---|---|
| Fond d'écran | *Desktop* : `Wallpaper`, `Pattern` | xfdesktop | `xfconf-query` sur `/backdrop/screen0/monitor0/workspace0/last-image`. Le motif est converti en PNG. |
| Couleurs | *Colors* | Thème GTK généré, thème xfwm4 | Génération de fichiers `gtk.css` et `themerc` |
| Métriques de fenêtre | *Metrics* | xfwm4 (hauteur de titre, bordures, boutons) | Thème xfwm4 généré dans `~/.themes/<nom>/xfwm4/` |
| Polices | *Metrics* (`CaptionFont`, `MenuFont`) | `xsettings` (`Gtk/FontName`), police des titres xfwm4 | `xfconf-query -c xsettings` |
| Icônes | *Icons* et fichiers `.ico` | Thème d'icônes freedesktop | Conversion, `index.theme`, `Net/IconThemeName` |
| Curseurs | *Cursors* et fichiers `.cur` / `.ani` | Thème Xcursor | Conversion, `index.theme`, `Gtk/CursorThemeName` |
| Sons | *Sounds* et fichiers `.wav` | Thème sonore freedesktop | `Net/SoundThemeName` |

La table de correspondance des noms (`Arrow` vers `left_ptr`, `Hand` vers `hand2`, `Ding` vers `bell`, etc.) est stockée dans un fichier TOML éditable.

## 6. Exigences non fonctionnelles

- **NF-01** Rust stable, egui et eframe. Cible : Linux x86_64, XFCE 4.18 et plus.
- **NF-02** Chargement d'un `.themepack` de 10 Mo en moins d'une seconde. Extraction et conversion dans un thread séparé, sans bloquer l'interface.
- **NF-03** Sécurité : écriture uniquement dans le dossier personnel. Jamais dans `/usr` ni `/etc`. Aucun exécutable du thème n'est lancé.
- **NF-04** Robustesse : un fichier corrompu affiche un message d'erreur sans faire planter l'application. Aucun `unwrap` sur une donnée d'entrée.
- **NF-05** Réversibilité : toute application peut être annulée grâce à l'instantané.
- **NF-06** Dépendances système vérifiées au démarrage (`xfconf-query`, `xfwm4`). Un message explicite signale l'absence d'un outil.
- **NF-07** L'outil ne distribue aucune ressource Microsoft. Un avertissement rappelle que les thèmes d'origine peuvent être soumis au droit d'auteur.
- **NF-08** Interface en français en v1, avec les chaînes externalisées pour une future traduction.
- **NF-09** Livraison : binaire unique, paquet `.deb` ou AppImage, fichier `.desktop` pour le menu XFCE.

## 7. Architecture technique (proposition)

**Crates envisagées :**
- `eframe` et `egui` pour l'interface ;
- `cab` pour la lecture des `.themepack` ;
- `zip` pour les archives ;
- `ini` ou `configparser`, avec `encoding_rs` pour l'encodage ;
- `image` pour les BMP, PNG et ICO (avec la crate `ico`) ;
- `rodio` pour la lecture des sons ;
- `serde` et `toml` pour la configuration et les tables de correspondance ;
- `xcursor` pour la lecture des curseurs. L'écriture est à implémenter (format documenté) ou à déléguer à `xcursorgen`.

**Modules :**
- `parse::pack` : extraction CAB et contrôle des chemins ;
- `parse::theme` : lecture du `.theme` vers un modèle `Theme` ;
- `convert::{cursor, icon, sound, wallpaper}` ;
- `apply::{xfconf, gtk, xfwm, icons, cursors, sounds, snapshot}` ;
- `ui::{preview, library, selection, log}` ;
- `config`.

**Modèle principal :** `Theme { meta, colors, metrics, fonts, wallpaper, cursors (rôles), icons, sounds, warnings }`.

## 8. Interface

- **Colonne gauche :** bibliothèque de thèmes avec vignettes.
- **Centre :** aperçu de la scène, avec onglets *Fond*, *Apparence*, *Curseurs*, *Icônes*, *Sons*, comme la fenêtre d'origine.
- **Colonne droite :** cases à cocher des catégories et bouton « Appliquer ».
- **Bas :** journal des opérations.
- **Raccourcis :** `Ctrl+O` pour ouvrir, `Ctrl+Z` pour restaurer, `Échap` pour annuler.

## 9. Jalons

- **M0 :** extraction et parsing, avec tests sur des fichiers d'exemple.
- **M1 :** aperçu statique (couleurs, fenêtres, fond).
- **M2 :** conversion des curseurs, icônes, sons et fonds.
- **M3 :** application sélective, instantané et restauration.
- **M4 :** bibliothèque, vignettes, glisser-déposer.
- **M5 :** finitions, paquetage, documentation.

## 10. Critères d'acceptation

- Un `.themepack` Windows 98 se charge, et son aperçu est visuellement proche de l'original.
- Appliquer la seule catégorie « Curseurs » ne modifie ni le fond, ni les icônes, ni les sons. Le vérifier par comparaison des instantanés.
- La restauration rétablit exactement les valeurs `xfconf` précédentes.
- Un thème corrompu affiche un message d'erreur sans plantage.
- Après application, le fond et le curseur changent sans redémarrer la session.

## 11. Risques et questions ouvertes

- **Noms d'icônes et de sons :** la correspondance avec les noms freedesktop est longue. Il faut prévoir une table éditable dès le départ.
- **Curseurs animés (`.ani`) :** Xcursor gère l'animation, mais la conversion des images doit être soignée.
- **Métriques xfwm4 :** les épaisseurs de bordure et de titre sont limitées par ce que xfwm4 accepte.
- **Applications GTK3 et Qt :** la génération d'un thème GTK couvre les applications GTK. Qt n'est pas couvert en v1.
- **Police MS Sans Serif :** elle n'est pas libre. Il faudra un repli sur une police proche, comme DejaVu Sans à petite taille.

**Questions à trancher :**
1. Faut-il générer un thème GTK complet à partir des couleurs, ou se contenter de réglages de base ?
2. Les thèmes Windows 95 et 98 doivent-ils être traités de la même façon, ou certains réglages (fond en mosaïque ou étiré) demandent-ils un traitement distinct ?
3. Voulez-vous une application réelle pour votre usage personnel uniquement, ou une distribution publique ? Cela change les contraintes de licence et de paquetage.
