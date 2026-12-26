#!/usr/bin/env bash
# Installs the servers used by lab.sh on Debian or Ubuntu.
# Usage: sudo tests/servers/install.sh
#
# The three FTP servers refuse to be installed together, because each wants port 21. ProFTPD and
# Pure-FTPd are only unpacked in /opt: lab.sh starts them on its own ports.
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive

# Nothing must start by itself.
printf '#!/bin/sh\nexit 101\n' > /usr/sbin/policy-rc.d
chmod +x /usr/sbin/policy-rc.d

apt-get update -qq
apt-get install -y -qq vsftpd openssh-server openssl python3 \
  libmemcached11t64 libmemcachedutil2t64 libhiredis1.1.0 libsodium23
work="$(mktemp -d)"
cd "$work"
apt-get download -qq proftpd-core pure-ftpd
dpkg -x proftpd-core_*.deb /opt/proftpd-core
dpkg -x pure-ftpd_*.deb /opt/pure-ftpd
rm /usr/sbin/policy-rc.d
