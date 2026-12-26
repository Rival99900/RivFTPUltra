<div align="center">

<img src="assets/logo.svg" width="128" alt="RivFTPUltra logo">

# RivFTPUltra

**A modern FTP, FTPS and SFTP client for computers and phones,**<br>**which shows the files other programs miss.**

<a href="https://github.com/Rival99900/RivFTPUltra/releases/latest"><img src="https://img.shields.io/github/v/release/Rival99900/RivFTPUltra?style=flat-square&color=0b7791&labelColor=0b2e3a&label=release" alt="Release"></a>
<a href="https://github.com/Rival99900/RivFTPUltra/releases"><img src="https://img.shields.io/github/downloads/Rival99900/RivFTPUltra/total?style=flat-square&color=0b7791&labelColor=0b2e3a&label=downloads" alt="Downloads"></a>
<a href="https://github.com/Rival99900/RivFTPUltra/releases/latest"><img src="https://img.shields.io/github/downloads/Rival99900/RivFTPUltra/latest/total?style=flat-square&color=0b7791&labelColor=0b2e3a&label=downloads%20%28latest%29" alt="Downloads of the latest version"></a>
<a href="https://github.com/Rival99900/RivFTPUltra/actions/workflows/tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/Rival99900/RivFTPUltra/tests.yml?branch=main&style=flat-square&labelColor=0b2e3a&label=tests" alt="Tests"></a>
<a href="#install"><img src="https://img.shields.io/badge/systems-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Android%20%7C%20iOS-0b7791?style=flat-square&labelColor=0b2e3a" alt="Windows, macOS, Linux, Android, iOS"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0b7791?style=flat-square&labelColor=0b2e3a" alt="License MIT"></a>

<a href="#whats-new-in-11">What's new</a>&nbsp; · &nbsp;<a href="#features">Features</a>&nbsp; · &nbsp;<a href="#on-your-ps4-or-ps5">Consoles</a>&nbsp; · &nbsp;<a href="#install">Download</a>&nbsp; · &nbsp;<a href="#good-to-know">Good to know</a>&nbsp; · &nbsp;<a href="#build-it">Build it</a>&nbsp; · &nbsp;<a href="#support">Support</a>

English&nbsp; · &nbsp;<a href="README.fr.md">Français</a>

<img src="docs/images/main-en.webp" alt="Two servers side by side in RivFTPUltra">

<a href="https://ko-fi.com/rival960"><img src="assets/kofi-en.webp" height="44" alt="Support me on Ko-fi"></a>

</div>

## What's new in 1.1

<table>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/console.svg" width="30" alt="">

**Made for consoles too**

Go straight to your saves, trophies, games or homebrew. Folders such as `CUSA90001` show the name and the cover of the game, and accounts show their name.

</td>
<td width="50%" valign="top">

<img src="assets/icons/hidden.svg" width="30" alt="">

**Every hidden file, in one place**

One button looks through the server and lists all that is hidden. What a console leaves out of its lists shows up as _name only_.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/info.svg" width="30" alt="">

**Properties**

The real size of folders, what they contain, the full path, the owner and the SHA-256 of a file, on both sides.

</td>
<td width="50%" valign="top">

<img src="assets/icons/find.svg" width="30" alt="">

**Find words inside the files**

The search looks at the names, at the text of the files, or only at hidden items.

</td>
</tr>
</table>

Also new: back and forward like in a browser, copies and new files on your computer, rights applied to all that a folder contains, saved servers that can be duplicated, and favorites that no longer fail. The [changelog](CHANGELOG.md) has the full list.

## Features

<table>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/pages.svg" width="30" alt="">

**Several pages, like a browser**

One page for each server, with its own color. Duplicate a page, close it, or open the same ones at the next start.

</td>
<td width="50%" valign="top">

<img src="assets/icons/servers.svg" width="30" alt="">

**Two servers side by side**

The left side can show another server instead of your computer. Files go from one to the other without being written on your disk, or with a copy on one page and a paste on another.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/undo.svg" width="30" alt="">

**Deletions you can undo**

What you delete on a server moves to a hidden bin, and one click brings it back. If the server refuses a bin, the app says so and asks first.

</td>
<td width="50%" valign="top">

<img src="assets/icons/live.svg" width="30" alt="">

**Live folder**

Choose a folder of your computer: each file you save in it goes to the server at once.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/transfer.svg" width="30" alt="">

**Transfers that finish**

Several files at once, pause, resume after a cut, a speed limit, and a question before anything is replaced. If you want, each file is compared on both sides with SHA-256, on the servers that can do it.

</td>
<td width="50%" valign="top">

<img src="assets/icons/edit.svg" width="30" alt="">

**Edit on the server**

Here, with colors and the previous versions one click away, or in your own program: each save goes back to the server. You are warned if someone else changed the file.

</td>
</tr>
<tr>
<td width="50%" valign="top">

<img src="assets/icons/files.svg" width="30" alt="">

**Tools for many files**

A gallery with the pictures, renaming with a preview, search in the names and in the text, comparison of both sides, space used, properties, favorites.

</td>
<td width="50%" valign="top">

<img src="assets/icons/start.svg" width="30" alt="">

**Simple to start**

Choose "Website", "SSH server", "Console" or "NAS", paste an address, or let the app find the devices of your home network. Servers saved in FileZilla or in `~/.ssh/config` can be imported.

</td>
</tr>
<tr>
<td colspan="2" valign="top">

<img src="assets/icons/safe.svg" width="30" alt="">

**Safe by default**

Encryption is tried first, and nothing goes out in clear without your yes. A new certificate or SSH key is always shown. SSH agents and servers behind another one are supported. On computers, passwords live in the keychain of the system.

</td>
</tr>
</table>

English and French, light and dark. No account and no tracking.

### Hidden files

FTP never defined what a hidden file is. Each server hides what it wants, in its own way, and most programs only ask once. RivFTPUltra asks in every way it knows, compares the answers, and marks in amber what was left out.

| The server…                                             | What RivFTPUltra does                                                                     |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| hides names that start with a dot (vsftpd, Pure-FTPd)   | asks for the full list with `LIST -la`, next to the normal one                            |
| ignores `LIST -la`, or its file connections are blocked | asks through the command channel with `STAT -la`                                          |
| never lists certain files (ProFTPD `HideFiles`)         | **Look deeper** asks for about fifty common names, plus yours, and shows those that exist |
| leaves out what it cannot describe (consoles)           | asks for the names alone with `NLST`, and marks them _name only_                          |
| does not list a folder                                  | opens it when you type its path                                                           |

It works within the rights of your account. What the server forbids stays closed, and the app tells you so in plain words.

### On your PS4 or PS5

Start an FTP server on your own console (GoldHEN has one), choose **Console** in RivFTPUltra, and type its address.

| Folders of the console                         | Games by their name                           |
| ---------------------------------------------- | --------------------------------------------- |
| ![Folders](docs/images/console-places-en.webp) | ![Games](docs/images/console-games-en.webp)   |
| **Every hidden file**                          | **Properties**                                |
| ![Hidden](docs/images/console-hidden-en.webp)  | ![Properties](docs/images/properties-en.webp) |

- **Saves, trophies, games, updates, screenshots, homebrew, USB keys:** each one is a click away, for each account of the console.
- **Names and covers** are read from the console itself, from its `param.sfo` files. Nothing is asked on the internet.
- **What the console hides:** its servers often drop, without a word, the items that they cannot describe. RivFTPUltra asks for the names in another way and shows them.
- **Folders of the system** ask for a clear yes before they are changed or deleted, because the console may no longer start without them.
- **The bin stays on the same disk,** so that a deletion can be undone on `/data` as well as on a USB key.

### In pictures

| Gallery                                 | On a phone                            |
| --------------------------------------- | ------------------------------------- |
| ![Gallery](docs/images/gallery-en.webp) | ![Phone](docs/images/phone-en.webp)   |
| **Editor**                              | **About the server**                  |
| ![Editor](docs/images/editor-en.webp)   | ![Server](docs/images/server-en.webp) |

## Install

Get the file for your system from the [latest release](https://github.com/Rival99900/RivFTPUltra/releases/latest). While a release is being built, its files appear one after the other. Each name starts with the version, such as `RivFTPUltra-1.1.0-Windows-Setup.exe`.

| System                       | File                                 | Updates                    |
| ---------------------------- | ------------------------------------ | -------------------------- |
| Windows 10 and 11            | `…-Windows-Setup.exe`                | By themselves              |
| Windows, portable            | `…-Windows-Portable.exe`             | The app tells you          |
| Linux                        | `…-Linux.AppImage`                   | By themselves              |
| Ubuntu, Debian, Mint         | `…-Ubuntu-Debian-Chromebook-x64.deb` | The app tells you          |
| Chromebook, Intel or AMD     | `…-Ubuntu-Debian-Chromebook-x64.deb` | The app tells you          |
| Chromebook ARM, Raspberry Pi | `…-Chromebook-RaspberryPi-arm64.deb` | The app tells you          |
| macOS 11 and later           | `…-macOS.dmg` (Intel and Apple)      | By themselves              |
| Android 8 and later          | `…-Android.apk`                      | The app tells you          |
| iPhone and iPad, iOS 15      | `…-iPhone-iPad.ipa`                  | With SideStore or AltStore |

- **Windows** may say that the publisher is unknown: choose _More info_, then _Run anyway_.
- **macOS** blocks the first start, because the app is not signed by a paid Apple account: open _System Settings_, _Privacy & Security_, then _Open Anyway_.
- **AppImage:** allow it to run with `chmod +x`, then open it.
- **Chromebook:** turn on _Linux_ in the settings, then double-click the `.deb`. Most have an Intel or AMD processor (`x64`), the others need `arm64`.
- **Android** asks if you allow apps from your browser. The app then asks for access to your files, to show and fill your folders.

### iPhone and iPad

The IPA has no paid Apple signature. SideStore, AltStore, Sideloadly and similar tools sign it again with your own Apple account, which must be renewed every 7 days if it is free. SideStore and AltStore do it for you.

Add this source to SideStore or AltStore to get the app and its updates:

```
https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json
```

[Add to SideStore](https://intradeus.github.io/http-protocol-redirector?r=sidestore://source?url=https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json) or [add to AltStore](https://intradeus.github.io/http-protocol-redirector?r=altstore://source?url=https://github.com/Rival99900/RivFTPUltra/releases/latest/download/altstore-source.json). With Sideloadly, open the `.ipa` file.

## Good to know

- FTPS needs TLS 1.2 or later. Very old servers with TLS 1.0 are refused.
- The bin of a server is the folder `.rivftp-trash` in the home of your account, or on each disk of a console. It takes up space until you empty it.
- Between two servers, the files go through your computer, so its connection sets the speed.
- An item marked _name only_ is one that the server refuses to describe. RivFTPUltra shows that it exists, but it cannot give you rights that the server does not have.
- When you stop an upload, the part already sent stays on the server.
- Phones have no keychain that the app can use: passwords stay in its private folder, which other apps cannot open.
- On phones, keep the app open during a transfer. The screen stays on by itself.

## Shortcuts

<details>
<summary>Show the shortcuts</summary>

| Keys                                                                                     | Action                             |
| ---------------------------------------------------------------------------------------- | ---------------------------------- |
| <kbd>Ctrl</kbd> <kbd>K</kbd>                                                             | Find an action                     |
| <kbd>Ctrl</kbd> <kbd>T</kbd>, <kbd>Ctrl</kbd> <kbd>D</kbd>, <kbd>Ctrl</kbd> <kbd>W</kbd> | New page, duplicate it, close it   |
| <kbd>Ctrl</kbd> <kbd>Tab</kbd>, <kbd>Ctrl</kbd> <kbd>1</kbd> to <kbd>9</kbd>             | Go to another page                 |
| <kbd>Ctrl</kbd> <kbd>Enter</kbd>                                                         | Send or get the selection          |
| <kbd>Ctrl</kbd> <kbd>C</kbd>, <kbd>X</kbd>, <kbd>V</kbd>                                 | Copy, cut, paste, across pages too |
| <kbd>Enter</kbd>, <kbd>Backspace</kbd>, <kbd>Ctrl</kbd> <kbd>L</kbd>                     | Open, go up, go to a folder        |
| <kbd>Alt</kbd> <kbd>←</kbd>, <kbd>→</kbd>, <kbd>↑</kbd>                                  | Previous folder, next one, parent  |
| <kbd>Space</kbd>, <kbd>Alt</kbd> <kbd>Enter</kbd>                                        | Look at a file, properties         |
| <kbd>F2</kbd>, <kbd>Delete</kbd>, <kbd>Shift</kbd> <kbd>Delete</kbd>                     | Rename, delete, delete for good    |
| <kbd>Ctrl</kbd> <kbd>H</kbd>, <kbd>F5</kbd>                                              | Show or hide hidden files, refresh |

On a Mac, <kbd>⌘</kbd> takes the place of <kbd>Ctrl</kbd>.

</details>

## Build it

You need [Node.js](https://nodejs.org) 22 or later, [Rust](https://rustup.rs), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) of your system.

```sh
npm install
npm run app          # the app, with live reload
npx tauri build      # the installer
```

| Folder       | Content                                                                                 |
| ------------ | --------------------------------------------------------------------------------------- |
| `core/`      | The engine in Rust: FTP client, SFTP, listings, transfers. It knows nothing of windows  |
| `src/`       | The interface in React and TypeScript                                                   |
| `src-tauri/` | The apps for computers, Android and iPhone, which only carry messages                   |
| `tests/`     | Real servers, tests of the interface and of the releases, and a bridge to use a browser |
| `.github/`   | The builds of each system, and the script of the releases                               |

Put your own trials in `local/`: Git ignores it.

### Tests

```sh
npm test                         # a few seconds, nothing to install
sudo tests/servers/install.sh    # once, on Debian or Ubuntu
npm run lab                      # starts seven servers on this computer
npm run test:servers             # the engine against them
npm run test:ui                  # the interface, in a browser, on the same servers
```

The lab runs vsftpd (with and without encryption), ProFTPD, Pure-FTPd, OpenSSH and two small servers that behave like the ones on homebrew consoles. Each hides files in a different way. The tests run side by side, so all of them end in less than a minute once built.

### Releases

<details>
<summary>How a version is published</summary>

Push a tag such as `v1.1.0`. The first system that is ready creates the release, and the others add their files when they are done. When GitHub has no Mac to give, the jobs that wait are asked again, up to 50 times. The [Release workflow](.github/workflows/release.yml) needs four secrets:

| Secret                               | Content                        |
| ------------------------------------ | ------------------------------ |
| `TAURI_SIGNING_PRIVATE_KEY`          | The key that signs the updates |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Its password                   |
| `ANDROID_KEYSTORE_BASE64`            | The Android key, in base64     |
| `ANDROID_KEYSTORE_PASSWORD`          | Its password                   |

Keep both keys: without them, installed copies refuse the next versions.

</details>

## Support

<div align="center">

RivFTPUltra is free, open source and without ads. If it saves you time, a coffee helps it go further.<br>A star on this page or a [report of what goes wrong](https://github.com/Rival99900/RivFTPUltra/issues) helps too.

<a href="https://ko-fi.com/rival960"><img src="assets/kofi-en.webp" height="44" alt="Support me on Ko-fi"></a>

</div>

## License

[MIT](LICENSE). Made by [Rival99900](https://github.com/Rival99900) with the help of Claude.

RivFTPUltra is not affiliated with FileZilla or with any console maker. Use it on servers and devices that you own or are allowed to use.
