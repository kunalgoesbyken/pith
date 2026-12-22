
### macOS (Apple silicon)

| File | How |
|---|---|
| [install-macos.sh](https://github.com/{{repo}}/releases/download/{{tag}}/install-macos.sh) | `curl -fsSL https://github.com/{{repo}}/releases/latest/download/install-macos.sh \| sh` installs Pith to `~/Applications` and opens it. Run it again to update, or with `-s -- --uninstall` to remove Pith. |
| [pith-macos-arm64.zip](https://github.com/{{repo}}/releases/download/{{tag}}/pith-macos-arm64.zip) | Unzip and move `Pith.app` to Applications. |

Pith is not notarized by Apple. The script checks the zip against `SHA256SUMS` and clears its quarantine flag; if you unzip it yourself, macOS blocks it the first time: open System Settings > Privacy & Security and click **Open Anyway**. Allow Accessibility for Pith when macOS asks. If macOS asks for Accessibility again after an update, the new build is not the one you allowed: the install script clears the old entry for you, and after a manual update you select Pith in the Accessibility list, click the minus button and open Pith again.
