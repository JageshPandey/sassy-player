# Video engine files

Sassy Player uses libmpv 0.42.0 to play video. It is free software under the
LGPL. The license text is in `LGPL-3.0.txt`.

`mpv-windows-x64.json` says which file to download and its checksum. The script
`apps/desktop/scripts/restore-windows-mpv.ps1` downloads it, checks it, and puts
it in `vendor/native/mpv/windows-x64`. Git ignores that folder.
