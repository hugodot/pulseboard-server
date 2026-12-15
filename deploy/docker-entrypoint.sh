#!/bin/sh
# Start-up for the Docker image.
#
# Everything the server keeps is under /data, where a volume is mounted. A
# new volume is empty and owned by root, so the server's own user could not
# write the database to it. This gives /data to that user, then runs the
# server as that user, not as root.
set -e
mkdir -p /data/firmware
chown -R pulseboard:pulseboard /data
exec setpriv --reuid=pulseboard --regid=pulseboard --init-groups "$@"
