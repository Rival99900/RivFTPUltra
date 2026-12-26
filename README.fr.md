<div align="center">

<img src="assets/logo.svg" width="112" alt="Logo de RivFTPUltra">

# RivFTPUltra

Un client FTP, FTPS et SFTP moderne, qui montre les fichiers que les autres logiciels ratent.

[English](README.md) | Français

![RivFTPUltra envoie et récupère des fichiers](docs/images/main-fr.webp)

</div>

## Pourquoi un client FTP de plus ?

Le FTP n'a jamais défini ce qu'est un fichier caché. Chaque serveur cache ce qu'il veut, à sa façon, et la plupart des logiciels ne demandent qu'une fois. RivFTPUltra demande de toutes les façons qu'il connaît, compare les réponses, et marque en ambre ce qui avait été omis.

| Le serveur…                                                    | Ce que fait RivFTPUltra                                                                                        |
| -------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| cache les noms qui commencent par un point (vsftpd, Pure-FTPd) | demande la liste complète avec `LIST -la`, en plus de la liste normale                                         |
| ignore `LIST -la`, ou ses connexions de fichiers sont bloquées | passe par le canal de commande avec `STAT -la`                                                                 |
| ne liste jamais certains fichiers (`HideFiles` de ProFTPD)     | **Chercher plus loin** demande une soixantaine de noms courants, plus les vôtres, et affiche ceux qui existent |
| ne liste pas un dossier                                        | l'ouvre quand vous tapez son chemin                                                                            |

Les droits utilisés sont ceux de votre compte. Ce que le serveur interdit reste fermé, et l'application vous le dit avec des mots simples.

## Ce qu'il fait

- **Simple à démarrer.** Choisissez « Site web », « Serveur SSH », « Console » ou « NAS », ou collez une adresse. Les serveurs enregistrés dans FileZilla peuvent être importés.
- **Sûr par défaut.** Le chiffrement est essayé d'abord, et rien ne part en clair sans votre accord. Un nouveau certificat ou une nouvelle clé SSH est toujours affiché. Les mots de passe vont dans le trousseau du système, jamais dans un fichier.
- **Des transferts qui se terminent.** Plusieurs fichiers à la fois, pause, reprise après une coupure, contrôle de la taille à la fin, et une question avant tout remplacement.
- **Modifier sur le serveur.** Texte en couleurs, images, fichiers binaires. La version précédente est gardée sur votre ordinateur, et vous êtes prévenu si quelqu'un d'autre a modifié le fichier.
- **Des outils pour des dossiers entiers.** Recherche avec les fichiers cachés, comparaison des deux côtés, ce qui prend de la place, et un vrai test de ce que votre compte a le droit de faire.
- **Au clavier aussi.** Onglets, glisser-déposer, et toutes les actions derrière <kbd>Ctrl</kbd> <kbd>K</kbd>.
- Français et anglais, clair et sombre, environ 3 Mo à télécharger sous Windows. Pas de compte ni de pistage.

| Accueil                              | À propos du serveur                    |
| ------------------------------------ | -------------------------------------- |
| ![Accueil](docs/images/home-fr.webp) | ![Serveur](docs/images/server-fr.webp) |

## Bon à savoir

- Le FTPS demande TLS 1.2 ou plus récent. Les très vieux serveurs en TLS 1.0 sont refusés.
- Un serveur n'a pas de corbeille : y supprimer un fichier est définitif, et l'application demande avant.
- Quand vous arrêtez un envoi, la partie déjà envoyée reste sur le serveur.
- Sous Windows, l'application utilise WebView2, déjà présent dans Windows 10 et 11.

## Raccourcis

| Touches                                        | Action                                  |
| ---------------------------------------------- | --------------------------------------- |
| <kbd>Entrée</kbd>, <kbd>Retour arrière</kbd>   | Ouvrir, remonter                        |
| <kbd>Ctrl</kbd> <kbd>Entrée</kbd>              | Envoyer ou récupérer la sélection       |
| <kbd>F2</kbd>, <kbd>Suppr</kbd>, <kbd>F5</kbd> | Renommer, supprimer, actualiser         |
| <kbd>Ctrl</kbd> <kbd>H</kbd>                   | Afficher ou masquer les fichiers cachés |
| <kbd>Ctrl</kbd> <kbd>L</kbd>                   | Aller à un dossier                      |
| <kbd>Ctrl</kbd> <kbd>K</kbd>                   | Trouver une action                      |

## Le compiler, le tester

La marche à suivre est dans le [README anglais](README.md#build-it).

## Licence

[MIT](LICENSE). Fait par [Rival99900](https://github.com/Rival99900) avec l'aide de Claude.

RivFTPUltra n'est lié ni à FileZilla ni à un fabricant de consoles. Utilisez-le sur des serveurs et des appareils qui sont à vous, ou que vous avez le droit d'utiliser.
