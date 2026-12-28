# Send an update

One double click sends a new version to everyone who uses Sassy Player.

## Send it

1. Change the code and try the app on your computer.
2. Double click `tools/release/Publish Update.cmd`.
3. Type the new version, or press `Enter` to use the suggested one.
4. Write what is new, one change per line. Press `Enter` on an empty line to finish.
5. Wait. It checks the code, builds the installer and signs it. This takes around 10
   to 15 minutes.
6. Look at the list of changed files. Type `yes` to publish.

The new version is now on the
[Releases page](https://github.com/JageshPandey/sassy-player/releases), and every
installed app will find it.

To try all steps without sending anything, run this in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File tools/release/release.ps1 -NoPublish
```

## Which version number?

| Change | Example |
| --- | --- |
| Only fixes | 3.10.2 to 3.10.3 |
| Something new | 3.10.2 to 3.11.0 |
| A very big change | 3.10.2 to 4.0.0 |

## What people see

The app looks for a new version 15 seconds after it opens, then every 12 hours. When
it finds one, a small card appears in the player:

- **Update and restart** downloads the update, installs it and opens the app again.
- **What's new** opens your list of changes.
- **Later** closes the card until the app starts again.

The card shows with the controls, so it never covers a playing video. The same buttons
are in **Settings > About**. Settings, history and bookmarks stay.

Most updates are a small download, because the video engine is only sent when it
changed.

## Keep the update key safe

Every update is signed with a private key. The app refuses an update that was not
signed with it, even if someone takes over the GitHub account.

The key is one small file on the developer's computer:

`C:\Users\<you>\Sassy Player Keys\update-key.txt`

- **Copy it to a safe second place**, like a USB stick.
- Never share it and never put it in this project.
- If it is lost, installed apps cannot be updated any more. People would have to
  download the new installer by hand.
- On a new computer, put the file back in the same folder.

If you make your own version of this app, change the repository name in
`crates/sassy-updater/src/lib.rs`, remove `update-key.pub`, and make your own key:

```powershell
. ./tools/release/signing.ps1
New-UpdateKey
```

## If something goes wrong

- **A check failed.** Nothing was sent. Fix the problem and start again with the same
  version.
- **You published a bad version.** Fix it and send a higher version. Delete the bad
  one on the Releases page, so nobody else gets it.
- **The update does not finish on one computer.** The app is probably in Program Files.
  See [Install and remove](install.md).
- **"Please run gh auth login".** GitHub signed you out. Run `gh auth login` in
  PowerShell and follow the steps.

## What you need

Everything from [Build](build.md), plus NSIS, Node.js, Python and the GitHub CLI. The
[Handbook](handbook.md) shows how to set up a new computer.
