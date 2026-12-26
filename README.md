<div align="center">

<img src="assets/logo.svg" width="112" alt="RivFTPUltra logo">

# RivFTPUltra

A modern FTP, FTPS and SFTP client for computers and phones, which shows the files other programs miss.

English | [Français](README.fr.md)

![Two servers side by side in RivFTPUltra](docs/images/main-en.webp)

</div>

## Why another FTP client?

FTP never defined what a hidden file is. Each server hides what it wants, in its own way, and most programs only ask once. RivFTPUltra asks in every way it knows, compares the answers, and marks in amber what was left out.

| The server…                                             | What RivFTPUltra does                                                                     |
| ------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| hides names that start with a dot (vsftpd, Pure-FTPd)   | asks for the full list with `LIST -la`, next to the normal one                            |
| ignores `LIST -la`, or its file connections are blocked | asks through the command channel with `STAT -la`                                          |
| never lists certain files (ProFTPD `HideFiles`)         | **Look deeper** asks for about sixty common names, plus yours, and shows those that exist |
| does not list a folder                                  | opens it when you type its path                                                           |

It works within the rights of your account. What the server forbids stays closed, and the app tells you so in plain words.

## What it does

**Several pages, like a browser.** One page for each server, with its own color. Duplicate a page, close it, or open the same ones at the next start.

**Two servers side by side.** The left side can show another server instead of your computer. Files go from one to the other without being written on your disk, or with a copy on one page and a paste on another.

**Deletions you can undo.** What you delete on a server moves to a hidden bin, and one click brings it back. If the server refuses a bin, the app says so and asks first.

**Live folder.** Choose a folder of your computer: each file you save in it goes to the server at once.

**Transfers that finish.** Several files at once, pause, resume after a cut, a speed limit, and a question before anything is replaced. If you want, each file is compared on both sides with SHA-256, on the servers that can do it.

**Edit on the server.** Here, with colors and the previous versions one click away, or in your own program: each save goes back to the server. You are warned if someone else changed the file.

**Tools for many files.** A gallery with the pictures, renaming with a preview, search with hidden files included, comparison of both sides, space used, favorites.

**Simple to start.** Choose "Website", "SSH server", "Console" or "NAS", paste an address, or let the app find the devices of your home network. Servers saved in FileZilla or in `~/.ssh/config` can be imported.

**Safe by default.** Encryption is tried first, and nothing goes out in clear without your yes. A new certificate or SSH key is always shown. SSH agents and servers behind another one are supported. On computers, passwords live in the keychain of the system.

English and French, light and dark. No account and no tracking.

| Gallery                                 | On a phone                            |
| --------------------------------------- | ------------------------------------- |
| ![Gallery](docs/images/gallery-en.webp) | ![Phone](docs/images/phone-en.webp)   |
| **Editor**                              | **About the server**                  |
| ![Editor](docs/images/editor-en.webp)   | ![Server](docs/images/server-en.webp) |

## Install

Get the file for your system from the [latest release](https://github.com/Rival99900/RivFTPUltra/releases/latest). While a release is being built, its files appear one after the other.

| System                   | File                                   | Updates                    |
| ------------------------ | -------------------------------------- | -------------------------- |
| Windows 10 and 11        | `win-x64-setup.exe`                    | By themselves              |
| Windows, portable        | `win-x64-portable.exe`                 | The app tells you          |
| Linux                    | `linux-x86_64.AppImage`                | By themselves              |
| Debian, Ubuntu           | `linux-amd64.deb`                      | The app tells you          |
| Chromebook, Raspberry Pi | `linux-amd64.deb` or `linux-arm64.deb` | The app tells you          |
| macOS 11 and later       | `mac-universal.dmg` (Intel and Apple)  | By themselves              |
| Android 8 and later      | `android.apk`                          | The app tells you          |
| iPhone and iPad, iOS 15  | `ios.ipa`                              | With SideStore or AltStore |

- **Windows** may say that the publisher is unknown: choose _More info_, then _Run anyway_.
- **macOS** blocks the first start, because the app is not signed by a paid Apple account: open _System Settings_, _Privacy & Security_, then _Open Anyway_.
- **AppImage:** allow it to run with `chmod +x`, then open it.
- **Chromebook:** turn on _Linux_ in the settings, then double-click the `.deb`. Most have an Intel or AMD processor (`amd64`), the others need `arm64`.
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
- The bin of a server is the folder `.rivftp-trash` in the home of your account. It takes up space until you empty it.
- Between two servers, the files go through your computer, so its connection sets the speed.
- When you stop an upload, the part already sent stays on the server.
- Phones have no keychain that the app can use: passwords stay in its private folder, which other apps cannot open.
- On phones, keep the app open during a transfer. The screen stays on by itself.

## Shortcuts

| Keys                                                                                     | Action                             |
| ---------------------------------------------------------------------------------------- | ---------------------------------- |
| <kbd>Ctrl</kbd> <kbd>K</kbd>                                                             | Find an action                     |
| <kbd>Ctrl</kbd> <kbd>T</kbd>, <kbd>Ctrl</kbd> <kbd>D</kbd>, <kbd>Ctrl</kbd> <kbd>W</kbd> | New page, duplicate it, close it   |
| <kbd>Ctrl</kbd> <kbd>Tab</kbd>, <kbd>Ctrl</kbd> <kbd>1</kbd> to <kbd>9</kbd>             | Go to another page                 |
| <kbd>Ctrl</kbd> <kbd>Enter</kbd>                                                         | Send or get the selection          |
| <kbd>Ctrl</kbd> <kbd>C</kbd>, <kbd>X</kbd>, <kbd>V</kbd>                                 | Copy, cut, paste, across pages too |
| <kbd>Enter</kbd>, <kbd>Backspace</kbd>, <kbd>Ctrl</kbd> <kbd>L</kbd>                     | Open, go up, go to a folder        |
| <kbd>F2</kbd>, <kbd>Delete</kbd>, <kbd>Shift</kbd> <kbd>Delete</kbd>                     | Rename, delete, delete for good    |
| <kbd>Ctrl</kbd> <kbd>H</kbd>, <kbd>F5</kbd>                                              | Show or hide hidden files, refresh |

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
npm run lab                      # starts six real servers on this computer
npm run test:servers             # the engine against them
npm run test:ui                  # the interface, in a browser, on the same servers
```

The lab runs vsftpd (with and without encryption), ProFTPD, Pure-FTPd, OpenSSH and a small server that behaves like the ones on homebrew consoles. Each hides files in a different way. The tests run side by side, so all of them end in less than a minute once built.

### Releases

Push a tag such as `v0.1.0`. The first system that is ready creates the release, and the others add their files when they are done. When GitHub has no Mac to give, the jobs that wait are asked again, up to 50 times. The [Release workflow](.github/workflows/release.yml) needs four secrets:

| Secret                               | Content                        |
| ------------------------------------ | ------------------------------ |
| `TAURI_SIGNING_PRIVATE_KEY`          | The key that signs the updates |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Its password                   |
| `ANDROID_KEYSTORE_BASE64`            | The Android key, in base64     |
| `ANDROID_KEYSTORE_PASSWORD`          | Its password                   |

Keep both keys: without them, installed copies refuse the next versions.

## License

[MIT](LICENSE). Made by [Rival99900](https://github.com/Rival99900) with the help of Claude.

RivFTPUltra is not affiliated with FileZilla or with any console maker. Use it on servers and devices that you own or are allowed to use.
