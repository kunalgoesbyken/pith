## Download

| System | File | How |
|---|---|---|
| Windows 10 and 11, with automatic updates | [pith-setup.exe](https://github.com/{{repo}}/releases/download/{{tag}}/pith-setup.exe) | Run it. It installs for your account without admin rights and updates itself. Windows may say the publisher is unknown, because it is not signed yet: click **More info**, then **Run anyway**. If Windows 11 says Smart App Control blocked it and offers no Run anyway button, see [Smart App Control](https://github.com/{{repo}}/blob/master/docs/verify.md#smartscreen-and-smart-app-control): turn it off or build from source. |
| Windows 10 and 11 | [pith.exe](https://github.com/{{repo}}/releases/download/{{tag}}/pith.exe) | Run it. Windows may say the publisher is unknown, because the exe is not signed yet: click **More info**, then **Run anyway**. If Windows 11 says Smart App Control blocked it and offers no Run anyway button, see [Smart App Control](https://github.com/{{repo}}/blob/master/docs/verify.md#smartscreen-and-smart-app-control): turn it off or build from source. |
| Windows, no install | [pith-{{version}}-x64-portable.zip](https://github.com/{{repo}}/releases/download/{{tag}}/pith-{{version}}-x64-portable.zip) | Unzip anywhere and run `pith.exe`. |
| Windows, Scoop | | `scoop bucket add pith https://github.com/{{repo}}`, then `scoop install pith`. |
| Ubuntu, Debian, Mint | [pith_amd64.deb](https://github.com/{{repo}}/releases/download/{{tag}}/pith_amd64.deb) | `sudo apt install ./pith_amd64.deb`, then open Pith from the app menu. |
| Any Linux, no sudo | [install.sh](https://github.com/{{repo}}/releases/download/{{tag}}/install.sh) | `curl -fsSL https://github.com/{{repo}}/releases/latest/download/install.sh \| sh` |
| Any Linux, one file | [pith-x86_64.AppImage](https://github.com/{{repo}}/releases/download/{{tag}}/pith-x86_64.AppImage) | Make it executable and double-click it. |
| Any Linux, tarball | [pith-linux-x86_64.tar.gz](https://github.com/{{repo}}/releases/download/{{tag}}/pith-linux-x86_64.tar.gz) | Unpack it and run `pith --allow-accessibility`. |

Which Linux desktops work, and what each needs, is in [docs/linux.md](https://github.com/{{repo}}/blob/{{tag}}/docs/linux.md). Check every file against `SHA256SUMS`, or with `gh attestation verify <file> --repo {{repo}}`. More in [verify.md](https://github.com/{{repo}}/blob/master/docs/verify.md).

Code signing policy: [pithtype.com/code-signing](https://pithtype.com/code-signing).
