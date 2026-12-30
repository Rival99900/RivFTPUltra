#!/usr/bin/env bash
# Starts real FTP and SFTP servers on this machine, each with its own way of hiding files.
# Usage: sudo tests/servers/lab.sh start|stop
#
#   2101  vsftpd        plain FTP, hides dotfiles unless the client asks with LIST -a
#   2102  vsftpd        FTPS, refuses data connections that do not reuse the TLS session
#   2103  ProFTPD       plain FTP, HideFiles: some files are never listed, but can be opened
#   2104  Pure-FTPd     plain FTP, LIST leaves dotfiles out but MLSD shows them
#   2105  OpenSSH       SFTP
#   2106  console.py    behaves like a homebrew console FTP: no FEAT, no MLSD, LIST only
#   2107  console.py    the other kind of console FTP, with the folders of an invented PS4
#   2108  OpenSSH       SSH without SFTP, as many routers: only SCP and the usual commands
#
# Everything lives in /tmp/rivftp-lab, a fixed path on purpose: this script removes it.
set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
readonly LAB=/tmp/rivftp-lab
readonly LAB_USER=rivlab
readonly LAB_PASS=rivlab-pass
PROFTPD="${PROFTPD:-$(command -v proftpd || echo /opt/proftpd-core/usr/sbin/proftpd)}"
PUREFTPD="${PUREFTPD:-$(command -v pure-ftpd || echo /opt/pure-ftpd/usr/sbin/pure-ftpd)}"

stop() {
  local file
  for file in /tmp/rivftp-lab/run/*.pid; do
    if [ -e "$file" ]; then kill "$(cat "$file")" 2>/dev/null || true; fi
  done
  sleep 0.3
}

tree() {
  local root="$1"
  mkdir -p "$root"/{public_html/{css,images,.well-known},.git/objects,.ssh,logs,backups/2025}
  printf '<!doctype html>\n<title>Demo</title>\n<h1>Hello</h1>\n' > "$root/public_html/index.html"
  printf 'body { margin: 0; }\n' > "$root/public_html/css/style.css"
  printf 'RewriteEngine On\n' > "$root/public_html/.htaccess"
  printf 'upload_max_filesize = 64M\n' > "$root/public_html/.user.ini"
  printf 'ok\n' > "$root/public_html/.well-known/security.txt"
  printf 'APP_ENV=demo\n' > "$root/.env"
  printf 'alias ll="ls -la"\n' > "$root/.bashrc"
  printf 'ref: refs/heads/main\n' > "$root/.git/HEAD"
  printf 'demo log\n' > "$root/logs/access.log"
  printf 'notes with spaces\n' > "$root/logs/my notes  2026.txt"
  printf 'accent\n' > "$root/logs/été à Noël.txt"
  printf 'old name\n' > "$root/logs/$(printf 'caf\xe9.txt')"
  printf 'secret report\n' > "$root/backups/secret-report.txt"
  head -c 3000000 /dev/urandom > "$root/backups/site-2025.zip"
  head -c 700000 /dev/urandom > "$root/backups/2025/photos.tar"
  ln -s public_html "$root/www"
  # Everything above is only read by the tests. Each one that writes has its own folder here.
  mkdir "$root/work"
  # The tests check the files on disk without being root.
  chown -R "$LAB_USER:$LAB_USER" "$root"
  chmod -R a+rwX "$root"
  mkdir -p "$root/locked"
  printf 'no\n' > "$root/locked/private.txt"
  chown -R root:root "$root/locked"
  chmod 700 "$root/locked"
}

vsftpd_conf() {
  cat <<CONF
listen=YES
listen_port=$1
background=NO
anonymous_enable=NO
local_enable=YES
write_enable=YES
chroot_local_user=YES
allow_writeable_chroot=YES
local_root=$2
secure_chroot_dir=$LAB/empty
pam_service_name=rivlab
pasv_min_port=$3
pasv_max_port=$4
chmod_enable=YES
seccomp_sandbox=NO
local_umask=000
file_open_mode=0666
max_per_ip=100
CONF
}

launch() {
  local name="$1"
  shift
  "$@" > "$LAB/run/$name.log" 2>&1 &
  echo $! > "$LAB/run/$name.pid"
}

start() {
  stop
  id "$LAB_USER" >/dev/null 2>&1 || useradd -m -s /bin/bash "$LAB_USER"
  echo "$LAB_USER:$LAB_PASS" | chpasswd
  rm -rf /tmp/rivftp-lab
  mkdir -p "$LAB/run" "$LAB/empty"
  chmod 777 "$LAB"
  local name
  for name in vsftpd vsftpd-tls proftpd pureftpd sftp scp console; do tree "$LAB/$name"; done

  openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj "/CN=rivftp.lab" \
    -keyout "$LAB/key.pem" -out "$LAB/cert.pem" 2>/dev/null
  chmod 600 "$LAB/key.pem"

  local service
  for service in rivlab proftpd pure-ftpd; do
    printf 'auth required pam_unix.so\naccount required pam_unix.so\n' > "/etc/pam.d/$service"
  done

  vsftpd_conf 2101 "$LAB/vsftpd" 41000 41099 > "$LAB/vsftpd.conf"
  {
    vsftpd_conf 2102 "$LAB/vsftpd-tls" 41100 41199
    cat <<CONF
ssl_enable=YES
force_local_data_ssl=YES
force_local_logins_ssl=YES
require_ssl_reuse=YES
ssl_ciphers=HIGH
rsa_cert_file=$LAB/cert.pem
rsa_private_key_file=$LAB/key.pem
CONF
  } > "$LAB/vsftpd-tls.conf"
  launch vsftpd vsftpd "$LAB/vsftpd.conf"
  launch vsftpd-tls vsftpd "$LAB/vsftpd-tls.conf"

  cat > "$LAB/proftpd.conf" <<CONF
ServerName "RivFTP lab"
ServerType standalone
Port 2103
User nobody
Group nogroup
PidFile $LAB/run/proftpd-daemon
ScoreboardFile $LAB/run/proftpd.score
DefaultRoot $LAB/proftpd
DefaultChdir /
UseIPv6 off
Umask 000 000
PassivePorts 41200 41299
RequireValidShell off
AllowOverwrite on
AllowStoreRestart on
AllowRetrieveRestart on
MaxInstances 200
WtmpLog off
<Directory />
  HideFiles "(^\\.env$|^secret-)"
</Directory>
CONF
  launch proftpd "$PROFTPD" -n -c "$LAB/proftpd.conf"

  usermod -d "$LAB/pureftpd" "$LAB_USER"
  launch pureftpd "$PUREFTPD" -S 127.0.0.1,2104 -l unix -A -E -c 200 -C 100 -p 41300:41399 -u 100 -U 000:000 -H \
    -g "$LAB/run/pureftpd-daemon"

  mkdir -p /run/sshd
  ssh-keygen -q -t ed25519 -N '' -f "$LAB/hostkey"
  ssh-keygen -q -t ed25519 -N 'open sesame' -f "$LAB/userkey"
  cp "$LAB/userkey.pub" "$LAB/authorized"
  chmod 644 "$LAB/userkey"
  cat > "$LAB/sshd.conf" <<CONF
Port 2105
ListenAddress 127.0.0.1
HostKey $LAB/hostkey
PidFile $LAB/run/sshd-daemon
AuthorizedKeysFile $LAB/authorized
StrictModes no
PasswordAuthentication yes
UsePAM no
MaxStartups 200
MaxSessions 50
Subsystem sftp internal-sftp -u 000 -d $LAB/sftp
CONF
  launch sshd "$(command -v sshd)" -D -f "$LAB/sshd.conf"
  # The same without SFTP, and with its own process number.
  sed -e 's/2105/2108/' -e '/^Subsystem/d' -e 's/sshd-daemon/scp-daemon/' "$LAB/sshd.conf" > "$LAB/scp.conf"
  # Like the others, it lets the tests change the files that arrive.
  echo 'ForceCommand umask 000; eval "$SSH_ORIGINAL_COMMAND"' >> "$LAB/scp.conf"
  launch scp "$(command -v sshd)" -D -f "$LAB/scp.conf"

  launch console python3 "$HERE/console.py" 2106 "$LAB/console"
  python3 "$HERE/console.py" tree "$LAB/ps4"
  mkdir "$LAB/ps4/data/work"
  chmod -R a+rwX "$LAB/ps4"
  launch ps4 python3 "$HERE/console.py" 2107 "$LAB/ps4" --strict

  sleep 1.5
  local port
  for port in 2101 2102 2103 2104 2105 2106 2107 2108; do
    if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then
      echo "$port up"
    else
      echo "$port DOWN"
      tail -n 5 "$LAB"/run/*.log
      exit 1
    fi
  done
}

case "${1:-}" in
  start) start ;;
  stop) stop ;;
  *)
    sed -n '2,14p' "$0"
    exit 2
    ;;
esac
