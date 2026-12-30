# Changelog

## 1.3.0

_Transfers that tell the truth, **SCP**, and **sixteen** new functions._

> **No more false "Failed".** A file that has arrived in full is a success, even when the console hangs up without a goodbye. And it keeps **its own name** from start to finish.

### **Transfers**

- **Real names:** a file comes down under its own name from the first byte. The temporary `.rivpart` extension is **gone**.
- **Safer replacements:** the older file stays whole until the new one has arrived.
- **Room first:** the free space on the disk is checked _before_ the transfer starts.
- **When everything is finished,** the app can close, or the computer can sleep or turn off, after a countdown that you can stop.
- **Transfers that were not finished** wait on the home page after a restart, and go on from where they stopped.
- **Go first:** a transfer that waits can pass in front of the others, and all the failed ones start again with one click.
- **Names that never travel:** `node_modules`, `*.psd` or your own, left behind when a folder is sent, fetched or compared.

### **Servers**

- **SCP,** for routers, boxes and small devices that have SSH without SFTP. The app switches to it _by itself_ when SFTP is missing.
- **Commands on SSH servers,** in the folder that is open.
- **Lock a server:** look and download, and _nothing_ can be changed there by mistake. A saved server can open locked each time.
- **Speed test:** how fast the server really goes, and the time that a gigabyte would take.
- **Save my console:** a dated copy of the saves, trophies and captures, with their size.

### **Files**

- **See the differences** between two versions of a text, line by line, also _before_ replacing a file.
- **Make both sides identical** from the comparison, after a look at what goes, what comes and what leaves for the bin.
- **Weigh the folders:** their size in the list, which can be sorted by it.
- **Select by name** with a pattern such as `*.jpg`, and invert the selection.
- **Sounds and videos** play in the app.

### **The app**

- **One-click tasks can start on their own,** every hour, day or week, _while the app is open_.
- **Size of the text:** everything can be larger or smaller, in the settings or with <kbd>Ctrl</kbd> <kbd>+</kbd>.

### **Fixed**

- **Files fetched from a console** were marked _"Failed"_ although they had arrived in full. Its server hangs up without the usual last word, and the app took it for a cut, started again, and gave up.
- **An upload** that had arrived in full is no longer sent again after a cut.
- **An older file** that is open in another program, or that an antivirus is reading, no longer makes the transfer fail at once.
- **A question about a file** that was paused, then resumed at once, could be taken for _"Keep the old one"_.
- **SSH servers without SFTP** kept the app waiting for _45 seconds_ before the answer.
- **In French,** a question mark could start a line alone.

## 1.2.0

Updates inside the app, fourteen new tools, and an iPhone source that works.

### **Updates**

- The update button installs the new version by itself, and first shows what is new. It also works for the portable version for Windows, the `.deb` packages and Android.
- On iPhone and iPad, it opens SideStore, AltStore or LiveContainer on the new version.
- **What's new** is in the settings, and appears once after each update.

### **The toolbox**

- **What changed?** remembers a folder, then tells what was added, changed or deleted since.
- **Recently changed:** the files of the last day, week or month, wherever they are.
- **Check-up:** speed, encryption, free space, and files that should not stay on a website.
- **Duplicates:** the same file in several places, compared by its content.
- **With a phone:** a QR code sends files to a phone, or receives its photos. No app, no cable, no cloud.
- **One ZIP:** get a whole folder as a single file, or open a ZIP on the server, even when the server cannot do it.
- **Warn me:** a message when something arrives, changes or leaves a folder.
- **One-click tasks:** send a folder or save a dated copy, from the home page.

### **Files**

- **History:** what you renamed, moved, created or deleted, with a way back. <kbd>Ctrl</kbd> <kbd>Z</kbd> undoes the last action.
- **Follow live:** the lines of a journal appear as they are written.
- **Notes:** write why a file matters. The note follows it when it is renamed.
- **What is it?** Properties explain about sixty usual files and folders in plain words, and whether they can go.
- <kbd>Ctrl</kbd> <kbd>V</kbd> turns a screenshot, a text or files copied in another program into files.
- `Thumbs.db`, `.DS_Store` and others can stay behind when a folder is sent.

### **Fixed**

- SideStore and AltStore refused the source: its dates were written in a way they cannot read. The buttons of the README now open the right app.
- The IPA is rebuilt in the shape that sideloading tools expect, and is read again before it is published.
- Two files with the same name deleted together no longer meet in the bin.

## 1.1.0

Consoles, hidden files, and many small things that were missing.

### **Consoles**

- **Folders of the console:** saves and trophies of each account, installed games, updates, screenshots, GoldHEN, Apollo, homebrew and USB keys, one click away.
- Folders such as `CUSA90001` show the name of the game, and its cover in the gallery. The filter finds games by their name too.
- `param.sfo` and `param.json` files open as a readable table.
- Folders that the console needs to start ask for a clear yes before they are changed or deleted.
- The bin of a console is on the same disk as what was deleted, so that it also works on USB keys.

### **Hidden files**

- **Find every hidden file** looks through the folder you are in, or the whole server.
- What a server leaves out of its lists because it cannot describe it now appears, marked "name only". Many console servers do this.
- Servers that only understand `LIST -a`, or whose `MLSD` stops at one bad item, are now read in full.
- "Look deeper" knows the usual names of consoles.

### **Files**

- **Properties:** the real size of folders, what they contain, the owner, the full path and the SHA-256, on both sides.
- The search also finds words inside the files.
- Previous and next folder, with the buttons, <kbd>Alt</kbd> <kbd>←</kbd> <kbd>→</kbd>, or the side buttons of the mouse.
- Files can be copied, duplicated and created on your computer too. Copying on the server now works everywhere, through your computer when the server cannot do it alone.
- Rights can reach all that a folder contains, only the files, or only the folders.
- <kbd>Space</kbd> looks at a file. A finished transfer can show its folder.
- A saved server can be duplicated, or changed without connecting. A search appears when there are many of them.

### **Fixed**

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
