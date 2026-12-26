<div align="center">

<img src="assets/logo.svg" width="128" alt="Logo de RivFTPUltra">

# RivFTPUltra

**Un client FTP, FTPS et SFTP moderne pour ordinateurs et téléphones,**<br>**qui montre les fichiers que les autres logiciels ratent.**

<a href="https://github.com/Rival99900/RivFTPUltra/releases/latest"><img src="https://img.shields.io/github/v/release/Rival99900/RivFTPUltra?style=flat-square&color=0b7791&labelColor=0b2e3a&label=version" alt="Version"></a>
<a href="https://github.com/Rival99900/RivFTPUltra/releases"><img src="https://img.shields.io/github/downloads/Rival99900/RivFTPUltra/total?style=flat-square&color=0b7791&labelColor=0b2e3a&label=t%C3%A9l%C3%A9chargements" alt="Téléchargements"></a>
<a href="https://github.com/Rival99900/RivFTPUltra/releases/latest"><img src="https://img.shields.io/github/downloads/Rival99900/RivFTPUltra/latest/total?style=flat-square&color=0b7791&labelColor=0b2e3a&label=t%C3%A9l%C3%A9chargements%20%28derni%C3%A8re%29" alt="Téléchargements de la dernière version"></a>
<a href="https://github.com/Rival99900/RivFTPUltra/actions/workflows/tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/Rival99900/RivFTPUltra/tests.yml?branch=main&style=flat-square&labelColor=0b2e3a&label=tests" alt="Tests"></a>
<a href="#installer"><img src="https://img.shields.io/badge/syst%C3%A8mes-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-0b7791?style=flat-square&labelColor=0b2e3a" alt="Windows, macOS, Linux, Android, iOS"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-MIT-0b7791?style=flat-square&labelColor=0b2e3a" alt="Licence MIT"></a>

<a href="#les-nouveautés-de-la-11">Nouveautés</a>&nbsp; · &nbsp;<a href="#fonctions">Fonctions</a>&nbsp; · &nbsp;<a href="#sur-votre-ps4-ou-ps5">Consoles</a>&nbsp; · &nbsp;<a href="#installer">Télécharger</a>&nbsp; · &nbsp;<a href="#bon-à-savoir">Bon à savoir</a>&nbsp; · &nbsp;<a href="#le-construire">Le construire</a>&nbsp; · &nbsp;<a href="#soutenir">Soutenir</a>

<a href="README.md">English</a>&nbsp; · &nbsp;Français

<img src="docs/images/main-fr.webp" alt="Deux serveurs côte à côte dans RivFTPUltra">

<a href="https://ko-fi.com/rival960"><img src="assets/kofi-fr.webp" height="44" alt="Me soutenir sur Ko-fi"></a>

</div>

## Les nouveautés de la 1.1

<table>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/console.svg" width="30" alt="">

**Pensé aussi pour les consoles**

Allez droit à vos sauvegardes, trophées, jeux ou homebrews. Les dossiers comme `CUSA90001` montrent le nom et la jaquette du jeu, et les comptes montrent leur nom.

</td>
<td width="50%" valign="top">

<img src="assets/icons/hidden.svg" width="30" alt="">

**Tous les fichiers cachés au même endroit**

Un bouton parcourt le serveur et liste tout ce qui est caché. Ce qu’une console omet dans ses listes apparaît avec _nom seul_.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/info.svg" width="30" alt="">

**Propriétés**

La vraie taille des dossiers, ce qu’ils contiennent, le chemin complet, le propriétaire et le SHA-256 d’un fichier, des deux côtés.

</td>
<td width="50%" valign="top">

<img src="assets/icons/find.svg" width="30" alt="">

**Chercher des mots dans les fichiers**

La recherche regarde les noms, le texte des fichiers, ou seulement ce qui est caché.

</td>
</tr>
</table>

Aussi : le retour et l’avance comme dans un navigateur, les copies et les nouveaux fichiers sur votre ordinateur, des droits appliqués à tout le contenu d’un dossier, des serveurs enregistrés à dupliquer, et des favoris qui n’échouent plus. Le [journal des versions](CHANGELOG.md) donne la liste complète, en anglais.

## Fonctions

<table>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/pages.svg" width="30" alt="">

**Plusieurs pages, comme un navigateur**

Une page par serveur, avec sa couleur. Dupliquez une page, fermez-la, ou retrouvez les mêmes au prochain démarrage.

</td>
<td width="50%" valign="top">

<img src="assets/icons/servers.svg" width="30" alt="">

**Deux serveurs côte à côte**

Le côté gauche peut montrer un autre serveur à la place de votre ordinateur. Les fichiers vont de l’un à l’autre sans être écrits sur votre disque, ou avec un copier sur une page et un coller sur une autre.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/undo.svg" width="30" alt="">

**Des suppressions qui s’annulent**

Ce que vous supprimez sur un serveur va dans une corbeille cachée, et un clic le ramène. Si le serveur refuse la corbeille, l’application le dit et demande d’abord.

</td>
<td width="50%" valign="top">

<img src="assets/icons/live.svg" width="30" alt="">

**Dossier en direct**

Choisissez un dossier de votre ordinateur : chaque fichier que vous y enregistrez part aussitôt sur le serveur.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/transfer.svg" width="30" alt="">

**Des transferts qui vont au bout**

Plusieurs fichiers à la fois, pause, reprise après une coupure, limite de vitesse, et une question avant de remplacer quoi que ce soit. Si vous le voulez, chaque fichier est comparé des deux côtés avec SHA-256, sur les serveurs qui savent le faire.

</td>
<td width="50%" valign="top">

<img src="assets/icons/edit.svg" width="30" alt="">

**Modifier sur le serveur**

Ici, avec des couleurs et les versions précédentes à un clic, ou dans votre propre logiciel : chaque enregistrement repart sur le serveur. Vous êtes prévenu si quelqu’un d’autre a changé le fichier.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/files.svg" width="30" alt="">

**Des outils pour beaucoup de fichiers**

Une galerie avec les images, le renommage avec aperçu, la recherche dans les noms et dans le texte, la comparaison des deux côtés, la place occupée, les propriétés, les favoris.

</td>
<td width="50%" valign="top">

<img src="assets/icons/start.svg" width="30" alt="">

**Simple pour commencer**

Choisissez « Site web », « Serveur SSH », « Console » ou « NAS », collez une adresse, ou laissez l’application trouver les appareils de votre réseau. Les serveurs de FileZilla ou de `~/.ssh/config` peuvent être importés.

</td>
</tr>
<tr>
<td colspan="2" valign="top">

<img src="assets/icons/safe.svg" width="30" alt="">

**Sûr par défaut**

Le chiffrement est essayé en premier, et rien ne part en clair sans votre accord. Un nouveau certificat ou une nouvelle clé SSH est toujours montré. Les agents SSH et les serveurs placés derrière un autre sont gérés. Sur ordinateur, les mots de passe vivent dans le trousseau du système.

</td>
</tr>
</table>

Anglais et français, clair et sombre. Pas de compte, pas de pistage.

### Les fichiers cachés

Le FTP n’a jamais défini ce qu’est un fichier caché. Chaque serveur cache ce qu’il veut, à sa façon, et la plupart des logiciels ne demandent qu’une fois. RivFTPUltra demande de toutes les façons qu’il connaît, compare les réponses, et marque en ambre ce qui avait été omis.

| Le serveur…                                                    | Ce que fait RivFTPUltra                                                                                         |
| -------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| cache les noms qui commencent par un point (vsftpd, Pure-FTPd) | demande la liste complète avec `LIST -la`, en plus de la normale                                                |
| ignore `LIST -la`, ou ses connexions de fichiers sont bloquées | demande par le canal des commandes avec `STAT -la`                                                              |
| ne liste jamais certains fichiers (`HideFiles` de ProFTPD)     | **Chercher plus loin** demande une cinquantaine de noms courants, plus les vôtres, et affiche ceux qui existent |
| omet ce qu’il n’arrive pas à décrire (consoles)                | demande les noms seuls avec `NLST`, et les marque _nom seul_                                                    |
| ne liste pas un dossier                                        | l’ouvre quand vous tapez son chemin                                                                             |

Il travaille avec les droits de votre compte. Ce que le serveur interdit reste fermé, et l’application vous le dit clairement.

### Sur votre PS4 ou PS5

Lancez un serveur FTP sur votre propre console (GoldHEN en a un), choisissez **Console** dans RivFTPUltra, et tapez son adresse.

| Dossiers de la console                          | Les jeux par leur nom                         |
| ----------------------------------------------- | --------------------------------------------- |
| ![Dossiers](docs/images/console-places-fr.webp) | ![Jeux](docs/images/console-games-fr.webp)    |
| **Tous les fichiers cachés**                    | **Propriétés**                                |
| ![Cachés](docs/images/console-hidden-fr.webp)   | ![Propriétés](docs/images/properties-fr.webp) |

- **Sauvegardes, trophées, jeux, mises à jour, captures, homebrews, clés USB :** chacun est à un clic, pour chaque compte de la console.
- **Les noms et les jaquettes** sont lus sur la console elle-même, dans ses fichiers `param.sfo`. Rien n’est demandé sur internet.
- **Ce que la console cache :** ses serveurs omettent souvent, sans le dire, les éléments qu’ils n’arrivent pas à décrire. RivFTPUltra demande les noms autrement et les montre.
- **Les dossiers du système** demandent un oui clair avant d’être changés ou supprimés, car la console risque de ne plus démarrer sans eux.
- **La corbeille reste sur le même disque :** une suppression s’annule sur `/data` comme sur une clé USB.

### En images

| Galerie                                 | Sur un téléphone                        |
| --------------------------------------- | --------------------------------------- |
| ![Galerie](docs/images/gallery-fr.webp) | ![Téléphone](docs/images/phone-fr.webp) |
| **Éditeur**                             | **À propos du serveur**                 |
| ![Éditeur](docs/images/editor-fr.webp)  | ![Serveur](docs/images/server-fr.webp)  |

## Installer

Prenez le fichier de votre système dans la [dernière version](https://github.com/Rival99900/RivFTPUltra/releases/latest). Pendant la fabrication d’une version, ses fichiers arrivent l’un après l’autre. Chaque nom commence par la version, comme `RivFTPUltra-1.1.0-Windows-Setup.exe`.

| Système                      | Fichier                              | Mises à jour                |
| ---------------------------- | ------------------------------------ | --------------------------- |
| Windows 10 et 11             | `…-Windows-Setup.exe`                | Toutes seules               |
| Windows, portable            | `…-Windows-Portable.exe`             | L’application vous prévient |
| Linux                        | `…-Linux.AppImage`                   | Toutes seules               |
| Ubuntu, Debian, Mint         | `…-Ubuntu-Debian-Chromebook-x64.deb` | L’application vous prévient |
| Chromebook, Intel ou AMD     | `…-Ubuntu-Debian-Chromebook-x64.deb` | L’application vous prévient |
| Chromebook ARM, Raspberry Pi | `…-Chromebook-RaspberryPi-arm64.deb` | L’application vous prévient |
| macOS 11 et plus récent      | `…-macOS.dmg` (Intel et Apple)       | Toutes seules               |
| Android 8 et plus récent     | `…-Android.apk`                      | L’application vous prévient |
| iPhone et iPad, iOS 15       | `…-iPhone-iPad.ipa`                  | Avec SideStore ou AltStore  |

- **Windows** peut dire que l’éditeur est inconnu : choisissez _Informations complémentaires_, puis _Exécuter quand même_.
- **macOS** bloque le premier démarrage, car l’application n’est pas signée par un compte Apple payant : ouvrez _Réglages Système_, _Confidentialité et sécurité_, puis _Ouvrir quand même_.
- **AppImage :** autorisez-la à s’exécuter avec `chmod +x`, puis ouvrez-la.
- **Chromebook :** activez _Linux_ dans les paramètres, puis double-cliquez sur le `.deb`. La plupart ont un processeur Intel ou AMD (`x64`), les autres prennent `arm64`.
- **Android** demande si vous autorisez les applications venues de votre navigateur. L’application demande ensuite l’accès à vos fichiers, pour montrer et remplir vos dossiers.

### iPhone et iPad

L’IPA n’a pas de signature Apple payante. SideStore, AltStore, Sideloadly et les outils du même genre la signent de nouveau avec votre propre compte Apple, à renouveler tous les 7 jours s’il est gratuit. SideStore et AltStore le font pour vous.

Ajoutez cette source dans SideStore ou AltStore pour avoir l’application et ses mises à jour :

```
https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json
```

[Ajouter à SideStore](https://intradeus.github.io/http-protocol-redirector?r=sidestore://source?url=https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json) ou [ajouter à AltStore](https://intradeus.github.io/http-protocol-redirector?r=altstore://source?url=https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json). Avec Sideloadly, ouvrez le fichier `.ipa`.

## Bon à savoir

- Le FTPS demande TLS 1.2 ou plus récent. Les très vieux serveurs en TLS 1.0 sont refusés.
- La corbeille d’un serveur est le dossier `.rivftp-trash`, à la racine de votre compte, ou sur chaque disque d’une console. Elle prend de la place tant que vous ne la videz pas.
- Entre deux serveurs, les fichiers passent par votre ordinateur : c’est sa connexion qui fixe la vitesse.
- Un élément marqué _nom seul_ est un élément que le serveur refuse de décrire. RivFTPUltra montre qu’il existe, mais ne peut pas vous donner des droits que le serveur n’a pas.
- Quand vous arrêtez un envoi, la partie déjà envoyée reste sur le serveur.
- Les téléphones n’ont pas de trousseau utilisable par l’application : les mots de passe restent dans son dossier privé, que les autres applications ne peuvent pas ouvrir.
- Sur téléphone, gardez l’application ouverte pendant un transfert. L’écran reste allumé tout seul.

## Raccourcis

<details>
<summary>Voir les raccourcis</summary>

| Touches                                                                                  | Action                                              |
| ---------------------------------------------------------------------------------------- | --------------------------------------------------- |
| <kbd>Ctrl</kbd> <kbd>K</kbd>                                                             | Trouver une action                                  |
| <kbd>Ctrl</kbd> <kbd>T</kbd>, <kbd>Ctrl</kbd> <kbd>D</kbd>, <kbd>Ctrl</kbd> <kbd>W</kbd> | Nouvelle page, la dupliquer, la fermer              |
| <kbd>Ctrl</kbd> <kbd>Tab</kbd>, <kbd>Ctrl</kbd> <kbd>1</kbd> à <kbd>9</kbd>              | Aller à une autre page                              |
| <kbd>Ctrl</kbd> <kbd>Entrée</kbd>                                                        | Envoyer ou récupérer la sélection                   |
| <kbd>Ctrl</kbd> <kbd>C</kbd>, <kbd>X</kbd>, <kbd>V</kbd>                                 | Copier, couper, coller, même entre deux pages       |
| <kbd>Entrée</kbd>, <kbd>Retour arrière</kbd>, <kbd>Ctrl</kbd> <kbd>L</kbd>               | Ouvrir, remonter, aller à un dossier                |
| <kbd>Alt</kbd> <kbd>←</kbd>, <kbd>→</kbd>, <kbd>↑</kbd>                                  | Dossier précédent, suivant, parent                  |
| <kbd>Espace</kbd>, <kbd>Alt</kbd> <kbd>Entrée</kbd>                                      | Regarder un fichier, propriétés                     |
| <kbd>F2</kbd>, <kbd>Suppr</kbd>, <kbd>Maj</kbd> <kbd>Suppr</kbd>                         | Renommer, supprimer, supprimer définitivement       |
| <kbd>Ctrl</kbd> <kbd>H</kbd>, <kbd>F5</kbd>                                              | Afficher ou masquer les fichiers cachés, actualiser |

Sur un Mac, <kbd>⌘</kbd> prend la place de <kbd>Ctrl</kbd>.

</details>

## Le construire

Il faut [Node.js](https://nodejs.org) 22 ou plus récent, [Rust](https://rustup.rs), et les [prérequis de Tauri](https://tauri.app/fr/start/prerequisites/) pour votre système.

```sh
npm install
npm run app          # l’application, avec rechargement automatique
npx tauri build      # l’installateur
```

| Dossier      | Contenu                                                                                             |
| ------------ | --------------------------------------------------------------------------------------------------- |
| `core/`      | Le moteur en Rust : client FTP, SFTP, listes, transferts. Il ignore tout des fenêtres               |
| `src/`       | L’interface en React et TypeScript                                                                  |
| `src-tauri/` | Les applications pour ordinateurs, Android et iPhone, qui ne font que passer les messages           |
| `tests/`     | De vrais serveurs, les tests de l’interface et des versions, et un pont pour utiliser un navigateur |
| `.github/`   | La fabrication pour chaque système, et le script des versions                                       |

Mettez vos propres essais dans `local/` : Git l’ignore.

### Tests

```sh
npm test                         # quelques secondes, rien à installer
sudo tests/servers/install.sh    # une fois, sur Debian ou Ubuntu
npm run lab                      # démarre sept serveurs sur cet ordinateur
npm run test:servers             # le moteur contre eux
npm run test:ui                  # l’interface, dans un navigateur, sur les mêmes serveurs
```

Le laboratoire lance vsftpd (avec et sans chiffrement), ProFTPD, Pure-FTPd, OpenSSH et deux petits serveurs qui se comportent comme ceux des consoles homebrew. Chacun cache les fichiers à sa façon. Les tests tournent en parallèle : une fois compilés, ils se terminent tous en moins d’une minute.

### Versions

<details>
<summary>Comment une version est publiée</summary>

Poussez un tag comme `v1.1.0`. Le premier système prêt crée la version, et les autres y ajoutent leurs fichiers dès qu’ils ont fini. Quand GitHub n’a pas de Mac à prêter, les tâches qui attendent sont redemandées, jusqu’à 50 fois. Le [workflow Release](.github/workflows/release.yml) demande quatre secrets :

| Secret                               | Contenu                           |
| ------------------------------------ | --------------------------------- |
| `TAURI_SIGNING_PRIVATE_KEY`          | La clé qui signe les mises à jour |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Son mot de passe                  |
| `ANDROID_KEYSTORE_BASE64`            | La clé Android, en base64         |
| `ANDROID_KEYSTORE_PASSWORD`          | Son mot de passe                  |

Gardez bien les deux clés : sans elles, les copies installées refusent les versions suivantes.

</details>

## Soutenir

<div align="center">

RivFTPUltra est gratuit, open source et sans publicité. S’il vous fait gagner du temps, un café l’aide à aller plus loin.<br>Une étoile sur cette page ou un [signalement de ce qui ne va pas](https://github.com/Rival99900/RivFTPUltra/issues) aide aussi.

<a href="https://ko-fi.com/rival960"><img src="assets/kofi-fr.webp" height="44" alt="Me soutenir sur Ko-fi"></a>

</div>

## Licence

[MIT](LICENSE). Fait par [Rival99900](https://github.com/Rival99900) avec l’aide de Claude.

RivFTPUltra n’est affilié ni à FileZilla ni à un fabricant de consoles. Utilisez-le sur des serveurs et des appareils qui vous appartiennent, ou que vous avez le droit d’utiliser.
