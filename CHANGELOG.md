# Changelog

## 1.1.0

Consoles, hidden files, and many small things that were missing.

**Consoles**

- **Folders of the console:** saves and trophies of each account, installed games, updates, screenshots, GoldHEN, Apollo, homebrew and USB keys, one click away.
- Folders such as `CUSA90001` show the name of the game, and its cover in the gallery. The filter finds games by their name too.
- `param.sfo` and `param.json` files open as a readable table.
- Folders that the console needs to start ask for a clear yes before they are changed or deleted.
- The bin of a console is on the same disk as what was deleted, so that it also works on USB keys.

**Hidden files**

- **Find every hidden file** looks through the folder you are in, or the whole server.
- What a server leaves out of its lists because it cannot describe it now appears, marked "name only". Many console servers do this.
- Servers that only understand `LIST -a`, or whose `MLSD` stops at one bad item, are now read in full.
- "Look deeper" knows the usual names of consoles.

**Files**

- **Properties:** the real size of folders, what they contain, the owner, the full path and the SHA-256, on both sides.
- The search also finds words inside the files.
- Previous and next folder, with the buttons, <kbd>Alt</kbd> <kbd>←</kbd> <kbd>→</kbd>, or the side buttons of the mouse.
- Files can be copied, duplicated and created on your computer too. Copying on the server now works everywhere, through your computer when the server cannot do it alone.
- Rights can reach all that a folder contains, only the files, or only the folders.
- <kbd>Space</kbd> looks at a file. A finished transfer can show its folder.
- A saved server can be duplicated, or changed without connecting. A search appears when there are many of them.

**Fixed**

- Adding a favorite, or changing a server that had just been used, failed with "invalid type: floating point".
- Trying again after a failed connection saved the same server twice.
- With a selection, the ⋮ menu had no way to create a folder.
- The window of the rights was cut off on phones, and menus could open outside the window.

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
