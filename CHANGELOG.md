# Changelog

## 0.1.0

First version.

- FTP, FTPS (explicit and implicit) and SFTP, with an engine written for this app.
- Hidden files: the server is asked in several ways (`MLSD`, `LIST -la`, `STAT -la`), and what it left out is marked. "Look deeper" finds files that no listing shows, by asking for their names.
- Two panes, tabs, drag and drop, full keyboard use, command palette.
- Transfers: several at once, pause, resume after a cut, size check, questions before replacing.
- Editor and viewer for text, pictures and binary files, with a backup of the previous version.
- Search on the server, folder comparison, disk usage, rights check.
- Passwords in the keychain of the system. New certificates and SSH keys are always shown first.
- English and French, light and dark.
