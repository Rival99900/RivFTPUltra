# Changelog

## 1.0.0

First version, for Windows, macOS, Linux, Chromebook, Android, iPhone and iPad.

- FTP, FTPS (explicit and implicit) and SFTP, with an engine written for this app. SSH agent, servers behind another one, active mode.
- Hidden files: the server is asked in several ways (`MLSD`, `LIST -la`, `STAT -la`), and what it left out is marked. "Look deeper" finds files that no listing shows, by asking for their names.
- Several pages, each with its color, and two servers side by side. Files go from one server to the other, or with copy and paste between pages.
- Deleting on a server can be undone, thanks to a hidden bin.
- Live folder: what you save on your computer goes to the server at once.
- Transfers: several at once, pause, resume after a cut, speed limit, size check, optional SHA-256 check, questions before replacing.
- Editor and viewer for text, pictures and binary files, with the previous versions. Files can also be edited in your own program.
- Gallery, renaming many items with a preview, favorites, search, folder comparison, space used, rights check.
- Finds the file servers of the home network. Imports servers from FileZilla and from the SSH configuration.
- Passwords in the keychain of the system. New certificates and SSH keys are always shown first.
- Updates by itself on Windows, macOS and AppImage, and through SideStore or AltStore on iPhone.
- English and French, light and dark, on large and small screens.
