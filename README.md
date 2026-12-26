<div align="center">

<img src="assets/logo.svg" width="112" alt="RivFTPUltra logo">

# RivFTPUltra

A modern FTP, FTPS and SFTP client that shows the files other programs miss.

English | [Français](README.fr.md)

![RivFTPUltra sending and getting files](docs/images/main-en.webp)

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

- **Simple to start.** Choose "Website", "SSH server", "Console" or "NAS", or paste an address. Servers saved in FileZilla can be imported.
- **Safe by default.** Encryption is tried first, and nothing goes out in clear without your yes. A new certificate or SSH key is always shown. Passwords live in the keychain of your system, never in a file.
- **Transfers that finish.** Several files at once, pause, resume after a cut, size check at the end, and a question before anything is replaced.
- **Edit on the server.** Text with colors, pictures, binary files. The previous version is kept on your computer, and you are warned if someone else changed the file.
- **Tools for whole folders.** Search with hidden files included, comparison of both sides, what takes up space, and a real test of what your account may do.
- **For keyboard people too.** Tabs, drag and drop, and every action behind <kbd>Ctrl</kbd> <kbd>K</kbd>.
- English and French, light and dark, about 3 MB to download on Windows. No account and no tracking.

| Editor                                | About the server                      |
| ------------------------------------- | ------------------------------------- |
| ![Editor](docs/images/editor-en.webp) | ![Server](docs/images/server-en.webp) |

## Good to know

- FTPS needs TLS 1.2 or later. Very old servers with TLS 1.0 are refused.
- A server has no recycle bin: deleting there is final, and the app asks first.
- When you stop an upload, the part already sent stays on the server.
- On Windows, the app uses WebView2, already present on Windows 10 and 11.

## Shortcuts

| Keys                                            | Action                    |
| ----------------------------------------------- | ------------------------- |
| <kbd>Enter</kbd>, <kbd>Backspace</kbd>          | Open, go up               |
| <kbd>Ctrl</kbd> <kbd>Enter</kbd>                | Send or get the selection |
| <kbd>F2</kbd>, <kbd>Delete</kbd>, <kbd>F5</kbd> | Rename, delete, refresh   |
| <kbd>Ctrl</kbd> <kbd>H</kbd>                    | Show or hide hidden files |
| <kbd>Ctrl</kbd> <kbd>L</kbd>                    | Go to a folder            |
| <kbd>Ctrl</kbd> <kbd>K</kbd>                    | Find an action            |

## Build it

You need [Node.js](https://nodejs.org) 22 or later, [Rust](https://rustup.rs), and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) of your system.

```sh
npm install
npm run app          # the app, with live reload
npx tauri build      # the installer
```

| Folder       | Content                                                                                |
| ------------ | -------------------------------------------------------------------------------------- |
| `core/`      | The engine in Rust: FTP client, SFTP, listings, transfers. It knows nothing of windows |
| `src-tauri/` | The desktop window, which only carries messages                                        |
| `src/`       | The interface in React and TypeScript                                                  |
| `bridge/`    | For development: the real engine behind a normal browser                               |
| `tests/`     | Real servers (`servers/`) and tests of the interface (`ui/`)                           |

### Tests

```sh
npm test                              # quick tests
sudo tests/servers/install.sh         # once, on Debian or Ubuntu
npm run test:lab                      # the engine against six real servers
npm run test:ui                       # the interface, in a browser, on the same servers
```

The lab runs vsftpd (with and without encryption), ProFTPD, Pure-FTPd, OpenSSH and a small server that behaves like the ones on homebrew consoles. Each hides files in a different way.

## License

[MIT](LICENSE). Made by [Rival99900](https://github.com/Rival99900) with the help of Claude.

RivFTPUltra is not affiliated with FileZilla or with any console maker. Use it on servers and devices that you own or are allowed to use.
