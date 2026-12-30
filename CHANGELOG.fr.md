# Nouveautés

## 1.3.0

_Des transferts qui disent la vérité, le **SCP**, et **seize** nouvelles fonctions._

> **Plus de faux « Échec ».** Un fichier arrivé en entier est une réussite, même quand la console raccroche sans dire au revoir. Et il garde **son vrai nom** du début à la fin.

### **Transferts**

- **Vrais noms :** un fichier reçu a le sien dès le premier octet. L’extension temporaire `.rivpart` a **disparu**.
- **Remplacements plus sûrs :** l’ancien fichier reste entier jusqu’à l’arrivée du nouveau.
- **La place d’abord :** l’espace libre du disque est vérifié _avant_ le départ.
- **Quand tout est terminé,** l’appli peut se fermer, ou l’ordinateur se mettre en veille ou s’éteindre, après un compte à rebours que vous pouvez arrêter.
- **Les transferts inachevés** attendent sur l’accueil après un redémarrage, et repartent de là où ils s’étaient arrêtés.
- **Passer en premier :** un transfert en attente peut doubler les autres, et tous les échecs repartent d’un clic.
- **Des noms à ne jamais transférer :** `node_modules`, `*.psd` ou les vôtres, laissés de côté quand un dossier est envoyé, récupéré ou comparé.

### **Serveurs**

- **Le SCP,** pour les routeurs, box et petits appareils qui ont le SSH sans le SFTP. L’appli y passe _toute seule_ quand le SFTP manque.
- **Des commandes sur les serveurs SSH,** dans le dossier ouvert.
- **Verrouiller un serveur :** regardez et récupérez, et _rien_ ne peut y être changé par erreur. Un serveur enregistré peut s’ouvrir verrouillé à chaque fois.
- **Test de vitesse :** la vraie vitesse du serveur, et le temps que prendrait un gigaoctet.
- **Sauvegarder ma console :** une copie datée des sauvegardes, trophées et captures, avec leur taille.

### **Fichiers**

- **Voir les différences** entre deux versions d’un texte, ligne par ligne, même _avant_ de remplacer un fichier.
- **Rendre les deux côtés identiques** depuis la comparaison, après avoir vu ce qui part, ce qui arrive et ce qui va à la corbeille.
- **Peser les dossiers :** leur taille dans la liste, qui peut être triée ainsi.
- **Sélectionner par nom** avec un modèle comme `*.jpg`, et inverser la sélection.
- **Les sons et les vidéos** se lisent dans l’appli.

### **L’appli**

- **Les tâches en un clic peuvent se lancer toutes seules,** chaque heure, jour ou semaine, _tant que l’appli est ouverte_.
- **Taille du texte :** tout peut être plus grand ou plus petit, dans les réglages ou avec <kbd>Ctrl</kbd> <kbd>+</kbd>.

### **Corrigé**

- **Des fichiers récupérés sur une console** étaient marqués _« Échec »_ alors qu’ils étaient arrivés en entier. Son serveur raccroche sans le dernier mot habituel, et l’appli croyait à une coupure, recommençait, puis abandonnait.
- **Un envoi** arrivé en entier n’est plus renvoyé après une coupure.
- **Un ancien fichier** ouvert dans un autre logiciel, ou lu par un antivirus, ne fait plus échouer le transfert aussitôt.
- **Une question sur un fichier** mise en pause, puis reprise aussitôt, pouvait être prise pour _« Garder l’ancien »_.
- **Les serveurs SSH sans SFTP** faisaient attendre _45 secondes_ avant la réponse.
- **Un point d’interrogation** pouvait commencer une ligne tout seul.

## 1.2.0

Les mises à jour dans l’appli, quatorze nouveaux outils, et une source iPhone qui marche.

### **Mises à jour**

- Le bouton installe lui-même la nouvelle version, et montre d’abord les nouveautés. Cela marche aussi avec la version portable de Windows, les paquets `.deb` et Android.
- Sur iPhone et iPad, il ouvre SideStore, AltStore ou LiveContainer sur la nouvelle version.
- Les **Nouveautés** sont dans les réglages, et s’affichent une fois après chaque mise à jour.

### **La boîte à outils**

- **Qu’est-ce qui a changé ?** retient un dossier, puis dit ce qui a été ajouté, modifié ou supprimé depuis.
- **Modifiés récemment :** les fichiers du jour, de la semaine ou du mois, où qu’ils soient.
- **Bilan de santé :** vitesse, chiffrement, place libre, et fichiers qui ne devraient pas rester sur un site.
- **Doublons :** le même fichier à plusieurs endroits, comparé par son contenu.
- **Avec un téléphone :** un QR code envoie des fichiers vers un téléphone, ou reçoit ses photos. Sans appli, sans câble, sans cloud.
- **Un seul ZIP :** récupérez un dossier entier en un seul fichier, ou ouvrez un ZIP sur le serveur, même quand le serveur ne sait pas le faire.
- **Me prévenir :** un message quand quelque chose arrive, change ou disparaît d’un dossier.
- **Tâches en un clic :** envoyez un dossier ou gardez-en une copie datée, depuis l’accueil.

### **Fichiers**

- **Historique :** ce que vous avez renommé, déplacé, créé ou supprimé, avec un retour possible. <kbd>Ctrl</kbd> <kbd>Z</kbd> annule la dernière action.
- **Suivre en direct :** les lignes d’un journal s’affichent au fur et à mesure.
- **Notes :** écrivez à quoi sert un fichier. La note le suit quand il est renommé.
- **C’est quoi ?** Les propriétés expliquent une soixantaine de fichiers et dossiers courants avec des mots simples, et disent s’ils peuvent partir.
- <kbd>Ctrl</kbd> <kbd>V</kbd> transforme en fichiers une capture d’écran, un texte ou des fichiers copiés dans un autre programme.
- `Thumbs.db`, `.DS_Store` et compagnie peuvent rester à la maison quand un dossier part.

### **Corrigé**

- SideStore et AltStore refusaient la source : ses dates étaient écrites d’une façon qu’ils ne savent pas lire. Les boutons du README ouvrent maintenant la bonne appli.
- L’IPA est refaite dans la forme qu’attendent les outils d’installation, et relue avant d’être publiée.
- Deux fichiers du même nom supprimés ensemble ne se croisent plus dans la corbeille.

## 1.1.0

Les consoles, les fichiers cachés, et beaucoup de petites choses qui manquaient.

### **Consoles**

- **Dossiers de la console :** sauvegardes et trophées de chaque compte, jeux installés, mises à jour, captures, GoldHEN, Apollo, homebrew et clés USB, à un clic.
- Les dossiers comme `CUSA90001` montrent le nom du jeu, et sa jaquette dans la galerie. Le filtre trouve aussi les jeux par leur nom.
- Les fichiers `param.sfo` et `param.json` s’ouvrent en tableau lisible.
- Les dossiers dont la console a besoin pour démarrer demandent un oui clair avant d’être modifiés ou supprimés.
- La corbeille d’une console est sur le même disque que ce qui est supprimé : elle marche aussi sur les clés USB.

### **Fichiers cachés**

- **Trouver tous les fichiers cachés** parcourt le dossier ouvert, ou tout le serveur.
- Ce qu’un serveur omet faute de pouvoir le décrire s’affiche maintenant avec la mention « nom seul ». Beaucoup de serveurs de console font cela.
- Les serveurs qui ne comprennent que `LIST -a`, ou dont le `MLSD` s’arrête au premier élément fautif, sont maintenant lus en entier.
- « Chercher plus loin » connaît les noms habituels des consoles.

### **Fichiers**

- **Propriétés :** la vraie taille des dossiers, leur contenu, le propriétaire, le chemin complet et le SHA-256, des deux côtés.
- La recherche trouve aussi des mots dans les fichiers.
- Dossier précédent et suivant, avec les boutons, <kbd>Alt</kbd> <kbd>←</kbd> <kbd>→</kbd>, ou les boutons latéraux de la souris.
- Les fichiers se copient, se dupliquent et se créent aussi sur votre ordinateur. La copie sur le serveur marche partout.
- Les droits peuvent toucher tout ce que contient un dossier, seulement les fichiers, ou seulement les dossiers.
- <kbd>Espace</kbd> jette un œil à un fichier. Un transfert terminé peut montrer son dossier.
- Un serveur enregistré se duplique, ou se modifie sans se connecter.

### **Corrigé**

- Ajouter un favori échouait avec « invalid type: floating point ».
- Réessayer après un échec enregistrait deux fois le même serveur.
- Avec une sélection, le menu ⋮ ne permettait pas de créer un dossier.
- La fenêtre des droits était coupée sur téléphone, et des menus s’ouvraient hors de la fenêtre.

## 1.0.0

La première version, pour Windows, macOS, Linux, Chromebook, Android, iPhone et iPad.
