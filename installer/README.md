# QS Trainer installer for Windows

**[Download QS-Trainer-Setup.msi](https://github.com/Mcstarcoin/Quicksurface_2027_Trainer/raw/main/installer/QS-Trainer-Setup.msi)** (version in [`VERSION`](VERSION); [what's new](../CHANGELOG.md))

## Install

1. Click the download link above. Your browser saves `QS-Trainer-Setup.msi` to your Downloads folder.
2. Double-click the file.
3. Windows may say **"Windows protected your PC"**. This appears because the installer is not code-signed yet. Click **More info**, then **Run anyway**.
4. Click **Next** through the setup, then **Install**. Windows asks for permission to make changes: click **Yes**.
5. Click **Finish**. Open **QS Trainer** from the Start menu or the new desktop icon.

## Update

When a new version is out, QS Trainer shows an **Update** button in the top-right corner. Download the installer again and run it. It replaces the old version and keeps your progress, notes and sample files.

## Uninstall

Open **Settings > Apps > Installed apps**, find **QS Trainer**, and choose **Uninstall**. Your progress stays in `%APPDATA%\qs-trainer` in case you reinstall. Delete that folder to remove it too.

## Check the download (optional)

`QS-Trainer-Setup.msi.sha256` holds the file's SHA-256 checksum. In PowerShell: `Get-FileHash .\QS-Trainer-Setup.msi`, and compare the result.

This file is the same installer that is attached to each [GitHub release](https://github.com/Mcstarcoin/Quicksurface_2027_Trainer/releases). It is copied here automatically after every release.
