#!/usr/bin/env bash
# Daily backup of the Pulseboard database on your own machine. See DEPLOY.md.
#
# Makes a consistent copy while the server runs, and keeps the last 14.
# The copy holds encrypted credentials: it is useless without the master
# key, and it must not be kept in the same place as the master key.
#
#   0 3 * * *  pulseboard  /usr/local/bin/pulseboard-backup
set -euo pipefail

DB="${PULSEBOARD_DB:-/var/lib/pulseboard/pulseboard.db}"
DIR="${PULSEBOARD_BACKUP_DIR:-/var/lib/pulseboard/backups}"

mkdir -p "$DIR"
PULSEBOARD_DB="$DB" /usr/local/bin/pulseboardserver backup "$DIR/pulseboard-$(date +%F).db"
ls -1t "$DIR"/pulseboard-*.db | tail -n +15 | xargs -r rm --
