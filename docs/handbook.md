# Handbook

Everything you need to take care of Sassy Player. Start here if you are new, or if you
come back after a long time.

## The important things

| What | Where |
| --- | --- |
| Code | <https://github.com/JageshPandey/sassy-player>, branch `main` |
| Installers for people | [Releases page](https://github.com/JageshPandey/sassy-player/releases) |
| Private update key | `C:\Users\<you>\Sassy Player Keys\update-key.txt`, plus a copy on a USB stick |
| Public update key | `crates/sassy-updater/src/update-key.pub` |
| Version number | `Cargo.toml`, the line that starts with `version =` |
| What is new in each version | `docs/releases/v<version>.md` |
| App text | `apps/desktop/native/src/player/locale/en-US.json` |
| Setup window text | `tools/windows-setup/text/en-US.json` |
| Project rules | [AGENTS.md](../AGENTS.md) |

Two things cannot be made again: **the private update key** and **access to the GitHub
account**. Keep a copy of the key. Turn on two-step sign-in for GitHub and save its
recovery codes.

## Set up a new computer

Do this once.

1. Open PowerShell and install the tools:

   ```powershell
   winget install -e --id Git.Git
   winget install -e --id GitHub.cli
   winget install -e --id Rustlang.Rustup
   winget install -e --id NSIS.NSIS
   winget install -e --id OpenJS.NodeJS.LTS
   winget install -e --id Python.Python.3.13
   winget install -e --id Microsoft.VisualStudio.2022.BuildTools
   ```

2. Open **Visual Studio Installer**, choose **Modify**, tick
   **Desktop development with C++** and install it.
3. Close PowerShell and open it again. Then sign in and get the code:

   ```powershell
   gh auth login
   gh repo clone JageshPandey/sassy-player
   cd sassy-player
   ```

4. Tell Git your name. Use the private address from **GitHub > Settings > Emails**, so
   your real email does not become public:

   ```powershell
   git config user.name "Your Name"
   git config user.email "<number>+<name>@users.noreply.github.com"
   ```

5. Copy `update-key.txt` from your backup to `C:\Users\<you>\Sassy Player Keys\`.
6. Test everything without sending anything:

   ```powershell
   powershell -ExecutionPolicy Bypass -File tools/release/release.ps1 -NoPublish
   ```

   It is ready when you see "Ready, but nothing was sent".

## Make a change

1. Get the newest code with `git pull`.
2. Change the code. [How it works](how-it-works.md) shows which folder does what.
3. Run the app. See [Build](build.md).
4. Run the checks and try the app by hand. See [Test](testing.md).
5. Send it to everyone. See [Send an update](updates.md).

After you publish, open the
[Actions page](https://github.com/JageshPandey/sassy-player/actions). A green tick means
GitHub checked the same code and found no problem.

## Check an update like a user

1. Before you publish, keep the older version installed.
2. Publish the new version.
3. Open the installed app and wait 15 seconds. The update card appears.
4. Press **Update and restart**. The app closes, updates and opens again.
5. **Settings > About** shows the new version.

The app must be in its normal folder. See [Install and remove](install.md).

## When something breaks

| Problem | What to do |
| --- | --- |
| "The update key is missing" | Copy the key from your backup to the folder above |
| "This update key does not match the app" | You have the wrong key file. Use the original backup |
| "GitHub has newer code" | Run `git pull`, then publish again |
| "Please install ... first" | Install that tool, then open PowerShell again |
| "Install NSIS" | `winget install -e --id NSIS.NSIS` |
| The app says libmpv is missing while testing | Run the first two lines in [Build](build.md) |
| The update does not finish on one computer | Check that the app is not in Program Files. See [Install and remove](install.md) |
| A bad version is out | Follow "If something goes wrong" in [Send an update](updates.md) |
| The update key is lost | Make a new key as shown in [Send an update](updates.md) and publish. People must download that version by hand once |

## Do not change these

They look strange, but they are needed.

- **Names with `openplayer_` and `dev.openplayer.`** Plugins find the app by them.
- **Storage names and the folder `dev.sassyplayer.app`.** People would lose their
  settings and history.
- **The credits in `NOTICE` and the GPL-3.0 license.** Sassy Player builds on the
  OpenPlayer project, and its license asks for this. Anyone who shares the app must also
  share its code.
- **`update-key.pub`.** Installed apps would refuse every new update.
- **The names of the files on the Releases page.** Installed apps look for them.

## All guides

| Guide | What is inside |
| --- | --- |
| [Install and remove](install.md) | Where the app goes, and why |
| [Build](build.md) | Build the app and the installer |
| [How it works](how-it-works.md) | The parts of the app |
| [Test](testing.md) | Automatic checks and checks by hand |
| [Send an update](updates.md) | Publish a new version |
| [Shortcuts](shortcuts.md) | Every key |
| [Plugins](plugins.md) | Add features |
| [Speed tests](../tools/benchmarks/README.md) | Measure the app |
