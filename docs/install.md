# Install and remove

## Install

1. Get **setup.exe** from the
   [latest release](https://github.com/JageshPandey/sassy-player/releases/latest).
2. Open it. Three things are already ticked. Click one to leave it out.
   - **Default player** opens your videos and music with Sassy Player. File types without an
     app are set at once. For the others, Windows opens a page after the setup, because it only
     accepts this choice from you.
   - **File icons** gives every file type an icon of its own. You see them on files that open with
     Sassy Player.
   - **Desktop shortcut** puts the player on the desktop.
3. Press **Install**.

If Windows shows a blue warning, click **More info**, then **Run anyway**.

## Where the app goes

`%LOCALAPPDATA%\Programs\SassyPlayer`

This is a folder inside your own Windows account. Paste the line above into File
Explorer to open it.

**Why not Program Files?** Program Files is shared by everyone on the computer, so
Windows asks for an administrator to change anything in it. In your own folder:

- You can install without an administrator password.
- Updates install with one click, without a permission question.
- The app never gets administrator rights that it does not need.

Many apps do the same, such as Visual Studio Code. Each person on a shared computer
installs their own copy.

**Please keep the normal folder.** The setup window lets you choose another one, and any
folder that you can write to works. Program Files does not work well: the setup needs
administrator rights there, and Windows asks for permission before every update.

## Move the app out of Program Files

1. Close Sassy Player.
2. Remove it in **Windows Settings > Apps > Installed apps**.
3. Open the setup file with a normal double click. Do not use "Run as administrator".
4. Check the folder in the setup window, then press **Install**.

Your settings and history stay.

## Remove

Open **Windows Settings > Apps > Installed apps**, find Sassy Player and choose
**Uninstall**. Settings and history stay on the computer. To delete them too, delete the
folders below.

## Folders on your computer

| Folder | What is inside |
| --- | --- |
| `%LOCALAPPDATA%\Programs\SassyPlayer` | The app |
| `%APPDATA%\dev.sassyplayer.app` | Settings, history and bookmarks |
| `%LOCALAPPDATA%\dev.sassyplayer.app` | Temporary files that make the app faster |
| `%LOCALAPPDATA%\Sassy Player\updates` | Downloaded updates |
