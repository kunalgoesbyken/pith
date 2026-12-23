# Verify your download

Every release carries `pith.exe`, a portable zip, the Windows installer `pith-setup.exe` with the update files it uses (`*.nupkg` and `*.json`), the Linux tarball, `pith-x86_64.AppImage`, `pith_amd64.deb`, the Linux `install.sh`, the macOS `pith-macos-arm64.zip` and `install-macos.sh` when a release includes macOS, and one `SHA256SUMS` that lists all of them. The install script checks the tarball against `SHA256SUMS` before it installs anything. GitHub Actions also signs a build provenance attestation for each of these files, `SHA256SUMS` included. It says which commit and which workflow of this repository built the file.

Check where the file came from (needs the [GitHub CLI](https://cli.github.com)):

```
gh attestation verify pith.exe --repo kunalgoesbyken/pith --signer-workflow kunalgoesbyken/pith/.github/workflows/release.yml
```

Use the same command with another file's name to check that file, including `SHA256SUMS`.

Check the file was not damaged or swapped in transit, with tools Windows already has:

```
certutil -hashfile pith.exe SHA256
certutil -hashfile pith-0.2.0-x64-portable.zip SHA256
```

Each hash must equal that file's own line in `SHA256SUMS` from the same release (use your version in the zip's name). The checksum alone proves less than the attestation: `SHA256SUMS` sits on the same release page, so whoever could replace the exe could replace the list too. Check the list's own attestation too.

## SmartScreen and Smart App Control

`pith.exe` is not code-signed. Signing certificates cost money every year, and Pith is a free project. SmartScreen judges an unsigned program by how many people have already run that exact file, so a new release shows "Windows protected your PC", and it can show again on the next release because each build is a new file. The warning means "not known yet", not "known bad". After the attestation or the hash checks out, choose More info, then Run anyway. Extracting the zip with Windows Explorer copies the download's mark of the web onto `pith.exe`, so the same prompt appears for the extracted file.

Windows 11 with Smart App Control turned on is stricter. For an unsigned program it asks Microsoft's cloud whether the file is known to be safe, and it blocks the file if not. It offers no Run anyway. Your choices are to build Pith from source (see [Build and test](architecture.md#build-and-test)), or to turn Smart App Control off. We have not verified how Smart App Control treats a binary you built yourself.

On older Windows 11 builds, Smart App Control could not be turned on again once you had turned it off, short of resetting the PC. A [2026 write-up](https://textslashplain.com/2026/04/28/smart-app-control/) says Windows 11 version 25H2 removed that limit (Windows Security app version 1000.29554 or later), and that you can switch it in Windows Security under App & browser control. We have not tested this ourselves, and it depends on your Windows build. Open that page first: if it lets you switch Smart App Control back on, turning it off to run Pith is not a one-way step. Turning it back on does not unblock an app it already blocked, so you may need to check Pith again afterwards.

## Check it yourself: Pith makes no network calls except these

Pith does not need the internet to suggest. These are every network call in its code. The model downloads, the calendar address and the update download happen only for a model you picked, a feature you turned on or an update you allowed:

| Call | When | Where to |
|---|---|---|
| Model download | On first start if the built-in model is not on disk, and when you pick a model in Settings that is not downloaded yet. Never if you use your own `model_path` or a `remote_url`. | `huggingface.co` at a pinned revision, which hands the file over from a Hugging Face download host (for example `us.aws.cdn.hf.co`). The file is checked against a SHA-256 in the source. |
| Search model download | Only if you turn on Memory and Search by meaning (`memory_meaning`, Windows): one 31 MB download, once. | `huggingface.co` at a pinned revision (`minishlab/blink-8M`), checked against a SHA-256 in the source. |
| Speech model download | Only if you turn on Dictation (`dictation`, Windows): one 44 MB download, once. | `huggingface.co` at a pinned revision (`lmz/candle-whisper`), checked against a SHA-256 in the source. |
| Calendar address | Only if you paste a secret iCal address under Connected sources (Windows) and turn the calendar on: one request when you turn it on, then one every 30 minutes, or 5 minutes after one that failed. `https` only; it sends no text of yours and no cookies, only an `If-None-Match` header when the last answer had an `ETag`. A `.ics` file path, Outlook and Thunderbird use no network. | The address you pasted |
| Update check | When you click Check for updates in the Windows tray, when Pith starts and then once a day unless you switch `check_updates` off. It sends no text and no identifier. A copy that is not installed with `pith-setup.exe` sends one request with a `pith/<version>` user agent. The installer copy sends one request, then up to 10 more for the small `releases.win.json` feed file of each of the newest 10 releases, with the Velopack library's default user agent. On a PC with AVX but no AVX2, the installer copy makes the same kind of check for the AVX build when Pith starts, and downloads it if one is found. | `api.github.com` (the list of releases of this repository) and, for the installer copy, `github.com` (the feed files) |
| Update download | Only in a copy installed with `pith-setup.exe`, when the check finds a newer release and `check_updates` is on (a manual click with it off only looks). The files are checked against the SHA-256 in the release's `releases.win.json`. | `github.com`, the release files of this repository |
| Your own server | Only if you set `remote_url`. The text before the caret goes to that server, and the tray and Settings say so. | The server you chose |

After the model is on disk, and if you switch `check_updates` off (it is on by default), never click Check for updates, never set `remote_url`, and leave Search by meaning, Dictation and the calendar address off, Pith makes no network calls at all. On Linux the daily check is the only update check; there is no tray item for it. The full list of what Pith keeps is in [docs/privacy.md](privacy.md), and the code for these calls is in `crates/infer/src/models.rs` (model downloads), `crates/infer/src/embed.rs` and `crates/infer/src/dictation/files.rs` (the search and speech models), `crates/infer/src/feed.rs` (the calendar address), `crates/infer/src/update.rs` and `crates/app/src/platform/installer.rs` (update checks) and `crates/infer/src/remote.rs`. Pith opens the release page, the issues page and, when you click Report this in Settings, Home, the bug form with your version, system, app name and the reason filled in, in your browser through the system; the browser, not Pith, then connects.

You do not have to take our word for it. These steps use tools your system already has.

### Windows

Download the model first, then watch. Start Pith, wait for the tray to say Ready, then type in any text box for a few minutes.

**Resource Monitor.** Press Win+R, type `resmon` and press Enter. Open the Network tab and tick `pith.exe` in the Processes list. Look at Network Activity and TCP Connections. With the model on disk and those features off you should see no remote address for `pith.exe`. Watch it also during the first start: there you will see the model download.

**Command line.** In a terminal:

```
tasklist /fi "imagename eq pith.exe"
netstat -ano | findstr <the PID from the first command>
```

No lines mean no connections. `netstat -b -n 5` from an elevated terminal prints the program name next to each connection and repeats every 5 seconds. In PowerShell, `Get-NetTCPConnection -OwningProcess (Get-Process pith).Id` lists the same thing.

**Block it with Windows Firewall.** From an elevated PowerShell, with the path to your `pith.exe`:

```
New-NetFirewallRule -DisplayName "Block Pith" -Direction Outbound -Program "C:\Path\To\pith.exe" -Action Block
```

Then restart Pith. Suggestions keep coming, because nothing in the typing path uses the network. Only the model download and Check for updates stop working, and they say so. Remove the rule afterwards with `Remove-NetFirewallRule -DisplayName "Block Pith"`. Do this after the model is downloaded, or the download is blocked too.

### Linux

```
ss -tup | grep pith
watch -n 1 "ss -tup | grep pith"
```

`ss -tup` lists TCP and UDP sockets with the program that owns them. With the model on disk you should see no line for `pith`. Linux has no calendar address, search model or speech model, so the update check and `remote_url` are the only other calls. Local Unix sockets, such as the connection to your desktop's message bus, are not network connections and are not in this list. For traffic per program, run `sudo nethogs` and look for `pith`.

If you find a connection that is not in the table above, that is a bug, and we want to hear about it. See [SECURITY.md](../SECURITY.md).
