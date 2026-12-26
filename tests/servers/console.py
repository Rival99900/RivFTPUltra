"""A tiny FTP server that behaves like the ones found on homebrew consoles.

No FEAT, no MLSD, no TLS, any login accepted, LIST options taken for a file name,
and a passive address that cannot be reached. What it cannot describe is left out of its lists
without a word; here, that is every broken link.

With `--strict`, it behaves like another family of these servers: MLSD gives up on the whole folder
for one item that cannot be described, LIST only understands `-a`, NLST gives every name, and the
root cannot be written, nor anything moved from one disk to another.

Usage: console.py PORT FOLDER [--strict]
       console.py tree FOLDER            makes the folders of an invented console
"""

import os
import socket
import struct
import sys
import threading
import time
import zlib

STRICT_ONLY = {"FEAT", "MLSD", "NLST"}


class Client(threading.Thread):
    def __init__(self, sock, root, strict):
        super().__init__(daemon=True)
        self.sock, self.root, self.strict = sock, root, strict
        # Two short answers in a row would otherwise wait 40 ms for each other.
        sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        self.cwd, self.rest, self.rename, self.data = "/", 0, None, None

    def say(self, text):
        self.sock.sendall((text + "\r\n").encode("utf-8", "surrogateescape"))

    def real(self, path):
        full = os.path.normpath(os.path.join(self.cwd, path or "."))
        return self.root + full.rstrip("/"), full

    def open_data(self):
        self.say("150 Opening data transfer")
        return self.data.accept()[0]

    def done(self, conn):
        conn.close()
        self.say("226 Transfer completed")

    @staticmethod
    def line(name, path):
        info = os.stat(path)
        kind = "d" if os.path.isdir(path) else "-"
        when = time.strftime("%b %d  %Y", time.localtime(info.st_mtime))
        return f"{kind}rwxrwxrwx 1 ps4 ps4 {info.st_size} {when} {name}\r\n"

    def run(self):
        self.say("220 FTP Server")
        buffer = b""
        while True:
            while b"\n" not in buffer:
                try:
                    chunk = self.sock.recv(4096)
                except OSError:
                    return
                if not chunk:
                    return
                buffer += chunk
            raw, buffer = buffer.split(b"\n", 1)
            line = raw.decode("utf-8", "surrogateescape").strip("\r")
            verb, _, arg = line.partition(" ")
            handler = getattr(self, "do_" + verb.lower(), None)
            try:
                if handler is None or (verb.upper() in STRICT_ONLY and not self.strict):
                    self.say("502 Sorry, command not implemented. :(")
                elif handler(arg) == "quit":
                    return
            except OSError:
                self.say("550 Error")

    def do_user(self, _):
        self.say("331 Username OK, need password")

    def do_pass(self, _):
        self.say("230 User logged in!")

    def do_syst(self, _):
        self.say("215 UNIX Type: L8")

    def do_type(self, _):
        self.say("200 Okay")

    def do_noop(self, _):
        self.say("200 No operation")

    def do_pwd(self, _):
        self.say(f'257 "{self.cwd}" is the current directory')

    def do_quit(self, _):
        self.say("221 Goodbye")
        self.sock.close()
        return "quit"

    def do_cwd(self, arg):
        real, full = self.real(arg)
        if os.path.isdir(real):
            self.cwd = full
            self.say("250 Requested file action okay, completed.")
        else:
            self.say("550 Invalid directory.")

    def do_pasv(self, _):
        self.data = socket.create_server(("127.0.0.1", 0))
        port = self.data.getsockname()[1]
        self.say(f"227 Entering Passive Mode (0,0,0,0,{port >> 8},{port & 255})")

    def do_list(self, arg):
        if self.strict and arg.startswith("-"):
            if arg != "-a":
                raise FileNotFoundError(arg)
            arg = ""
        real, _ = self.real(arg)
        conn = self.open_data()
        if os.path.isdir(real):
            for name in sorted(os.listdir(real)):
                if not os.path.exists(os.path.join(real, name)):
                    continue
                line = self.line(name, os.path.join(real, name))
                conn.sendall(line.encode("utf-8", "surrogateescape"))
        self.done(conn)

    def do_feat(self, _):
        self.say("211-Extensions supported:\r\n MLSD\r\n SIZE\r\n REST STREAM\r\n211 End")

    def do_mlsd(self, _):
        real, _ = self.real("")
        conn = self.open_data()
        for name in os.listdir(real):
            path = os.path.join(real, name)
            if not os.path.exists(path):
                conn.close()
                self.say("451 Requested action aborted. Local error in processing.")
                return
            info = os.stat(path)
            kind = "dir" if os.path.isdir(path) else "file"
            when = time.strftime("%Y%m%d%H%M%S", time.gmtime(info.st_mtime))
            line = f"type={kind};size={info.st_size};modify={when};unix.mode=0777; {name}\r\n"
            conn.sendall(line.encode("utf-8", "surrogateescape"))
        self.done(conn)

    def do_nlst(self, _):
        conn = self.open_data()
        for name in sorted(os.listdir(self.real("")[0])):
            conn.sendall((name + "\r\n").encode("utf-8", "surrogateescape"))
        self.done(conn)

    def disk(self, full):
        """The disk that holds a path, on a console: moving from one to another is refused."""
        parts = full.strip("/").split("/")
        return "/".join(parts[:2] if parts[0] == "mnt" else parts[:1])

    def do_size(self, arg):
        self.say(f"213 {os.path.getsize(self.real(arg)[0])}")

    def do_rest(self, arg):
        self.rest = int(arg)
        self.say(f"350 Resuming at {self.rest}")

    def do_retr(self, arg):
        with open(self.real(arg)[0], "rb") as file:
            file.seek(self.rest)
            self.rest = 0
            conn = self.open_data()
            while chunk := file.read(65536):
                conn.sendall(chunk)
        self.done(conn)

    def do_stor(self, arg):
        with open(self.real(arg)[0], "r+b" if self.rest else "wb") as file:
            file.seek(self.rest)
            self.rest = 0
            conn = self.open_data()
            while chunk := conn.recv(65536):
                file.write(chunk)
        self.done(conn)

    def do_dele(self, arg):
        os.remove(self.real(arg)[0])
        self.say("226 File deleted")

    def do_mkd(self, arg):
        if self.strict and "/" not in self.real(arg)[1].strip("/"):
            raise PermissionError(arg)
        os.mkdir(self.real(arg)[0])
        self.say("226 Directory created")

    def do_rmd(self, arg):
        os.rmdir(self.real(arg)[0])
        self.say("226 Directory deleted")

    def do_rnfr(self, arg):
        self.rename = self.real(arg)
        self.say("350 Ready for the new name")

    def do_rnto(self, arg):
        real, full = self.real(arg)
        if self.strict and self.disk(self.rename[1]) != self.disk(full):
            raise OSError("cross-device link")
        os.rename(self.rename[0], real)
        self.say("226 Rename completed")


def sfo(fields):
    """A param.sfo with these texts."""
    index, keys, data = b"", b"", b""
    for key, text in fields.items():
        value = text.encode() + b"\0"
        index += struct.pack("<HHIII", len(keys), 0x0204, len(value), len(value), len(data))
        keys += key.encode() + b"\0"
        data += value
    start = 20 + len(index)
    return struct.pack("<4sIIII", b"\0PSF", 0x101, start, start + len(keys), len(fields)) + index + keys + data


def picture(red, green, blue):
    """A square PNG of one color."""
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    row = b"\0" + bytes((red, green, blue)) * 64
    head = struct.pack(">IIBBBBB", 64, 64, 8, 2, 0, 0, 0)
    body = chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(row * 64)) + chunk(b"IEND", b"")
    return b"\x89PNG\r\n\x1a\n" + body


def make_tree(root):
    """Invented games and accounts, at the places where a real console keeps them."""
    def write(path, body=b""):
        full = os.path.join(root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "wb") as file:
            file.write(body)

    games = {"CUSA90001": "The Lighthouse Keeper", "CUSA90002": "Paper Boats", "CUSA90003": "Night Gardens"}
    colors = [(11, 119, 145), (240, 138, 36), (53, 167, 106)]
    for (number, name), color in zip(games.items(), colors):
        fields = {"APP_VER": "01.02", "CATEGORY": "gd", "TITLE": name, "TITLE_ID": number}
        write(f"system_data/priv/appmeta/{number}/param.sfo", sfo(fields))
        write(f"user/appmeta/{number}/icon0.png", picture(*color))
        write(f"user/app/{number}/app.pkg", b"demo" * 5000)
        write(f"user/home/10aa20bb/savedata/{number}/sdimg_sce_sdmemory", b"s" * 40_000)
    write("user/home/10aa20bb/username.dat", b"Marin".ljust(17, b"\0"))
    write("user/home/10aa20bb/trophy/data/list.dat", b"t" * 500)
    write("data/GoldHEN/config.ini", b"[Settings]\nFTP=1\n")
    write("data/GoldHEN/cheats/json/CUSA90001_01.02.json", b'{ "name": "The Lighthouse Keeper" }\n')
    write("data/notes.txt", b"hello\n")
    write("system_data/priv/mms/app.db", b"SQLite format 3\0" + b"\0" * 100)
    write("system/common/lib/demo.sprx", b"\x7fELF")
    write("mnt/usb0/PS4/readme.txt", b"usb\n")
    # What the server is not allowed to describe.
    for closed in ["system/vsh", "data/.locked", "mnt/sandbox", "user/license"]:
        os.symlink("/nowhere/at-all", os.path.join(root, closed))


def main():
    if sys.argv[1] == "tree":
        return make_tree(sys.argv[2])
    # The tests also touch these files from a normal account.
    os.umask(0)
    server = socket.create_server(("127.0.0.1", int(sys.argv[1])))
    while True:
        Client(server.accept()[0], sys.argv[2].rstrip("/"), "--strict" in sys.argv).start()


main()
