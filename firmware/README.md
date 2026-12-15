# Firmware images for over-the-air updates

Copy app images here as `pulseboard-<version>.bin`, for example
`pulseboard-0.4.0.bin`. Use the app image from the firmware's
`release/` folder, not the `-full.bin` one.

The server offers the newest image to a device only when the rollout is on
for that device or its shop, the device reports an older version, and the
server's public address is `https://`. See DEPLOY.md.

The images themselves are not committed.
