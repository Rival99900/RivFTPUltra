"""A tiny FTP server that behaves like the ones found on homebrew consoles.

No FEAT, no MLSD, no TLS, any login accepted, LIST options taken for a file name,
and a passive address that cannot be reached.
Usage: console.py PORT FOLDER
"""

import os
import socket
import sys
import threading
import time


class Client(threading.Thread):
    def __init__(self, sock, root):
        super().__init__(daemon=True)
        self.sock, self.root = sock, root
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
                if handler is None:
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
        real, _ = self.real(arg)
        conn = self.open_data()
        if os.path.isdir(real):
            for name in sorted(os.listdir(real)):
                line = self.line(name, os.path.join(real, name))
                conn.sendall(line.encode("utf-8", "surrogateescape"))
        self.done(conn)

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
        os.mkdir(self.real(arg)[0])
        self.say("226 Directory created")

    def do_rmd(self, arg):
        os.rmdir(self.real(arg)[0])
        self.say("226 Directory deleted")

    def do_rnfr(self, arg):
        self.rename = self.real(arg)[0]
        self.say("350 Ready for the new name")

    def do_rnto(self, arg):
        os.rename(self.rename, self.real(arg)[0])
        self.say("226 Rename completed")


def main():
    # The tests also touch these files from a normal account.
    os.umask(0)
    server = socket.create_server(("127.0.0.1", int(sys.argv[1])))
    while True:
        Client(server.accept()[0], sys.argv[2].rstrip("/")).start()


main()
