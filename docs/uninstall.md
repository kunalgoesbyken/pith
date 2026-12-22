# Uninstall Pith

Pith can run as one program that you start (`pith.exe`, the zip, Scoop), or be installed with `pith-setup.exe`. Removing it means quitting it, removing the program and deleting what it wrote. This page lists all of it, so nothing is left behind.

## Windows

What Pith writes:

| What | Where |
|---|---|
| Settings | `%APPDATA%\Pith\config\config.toml` |
| Models, `pith.log`, `stats.toml`, `updates.toml`, small marker files (`onboarded`, `running`, `paused`, `autostart-asked`), and the files of Your style, About you, Memory and the calendar link if you turned them on (`*.bin`, and `*.bin.bad` or `*.bin.locked` copies of a file Pith could not open) | `%LOCALAPPDATA%\Pith\data\` (the models are in its `models` folder) |
| Models, if you picked another Models folder | The folder you picked (`models_dir` in `config.toml`). Delete model and data leaves it alone. |
| Everything above except the shortcut and the registry value, in a portable copy | The `data` folder next to `pith.exe` |
| Start menu shortcut | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Pith.lnk`. Pith adds it each time it starts, if it is missing. |
| Start at login | One value named `Pith` in `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. The welcome window of a copy installed with `pith-setup.exe` offers it, already on. For any other copy it exists only if you turned on Start with Windows in Settings. |

That is all for the single exe. Pith adds no other registry keys, no services and no scheduled tasks, writes nothing under `Program Files`, and does not need administrator rights. The installer adds the entries described below. It only reads a few Windows settings, such as the dark theme and the Windows text suggestions switch. The `pith.exe` file stays where you put it.

### If you installed it with pith-setup.exe

The installer puts Pith in `%LOCALAPPDATA%\PithApp` (the program, a copy of each downloaded update in its `packages` folder, and `Update.exe`) and adds a Start menu shortcut and an entry in Settings, Apps, Installed apps. It does not use administrator rights and keeps its files apart from the folders in the table above. Remove it from Settings, Apps, Installed apps, Pith, Uninstall. That removes the program, the shortcut and the Start with Windows value when it starts this copy (one that starts another copy of Pith is left alone). It also deletes `%LOCALAPPDATA%\Pith\data`: the downloaded models, `pith.log`, the stats and everything Pith learned about you (Memory, Your style, About you, the calendar link). Nothing else can open those files, because they are encrypted for your Windows account, so they would only take up space and keep your sentences on disk. It keeps your settings, `%APPDATA%\Pith\config\config.toml`, so a later install picks them up. Quit Pith before you uninstall, so that it is not writing while the folder is removed. If another program holds a file open, that file stays; delete it yourself.

This happens only when you uninstall. An update never does it: the installer runs this step through Velopack's before-uninstall hook, which only `Update.exe uninstall` (the Uninstall button in Windows) triggers. An update runs the before-update and after-update hooks instead, and running `pith-setup.exe` again over an existing install does not run any uninstall hook. After an update your models and data are where they were.

If you picked another Models folder (`models_dir` in `config.toml`, or Settings, Model), the uninstall leaves it alone, and so does Delete model and data. That folder may hold other files, and models you also use in other programs. Pith tells you so in the Delete model and data question. Delete that folder yourself if you want the space back.

### If you installed it with Scoop

Quit Pith first, then run `scoop uninstall pith`. It removes the program, but not what Pith wrote. Turn off Start with Windows in Settings before you uninstall, then delete the Start menu shortcut and the two folders as in steps 4 and 5 below. Quit Pith before `scoop update` too, because Windows does not let it replace a running program.

### By hand

1. Quit Pith: tray icon, then Quit.
2. Open Pith's Settings, Privacy & data, and choose **Delete model and data**. This removes everything in `%LOCALAPPDATA%\Pith\data`, including the models and `style.bin`. It leaves your settings and an empty folder. You can skip this step and delete the folders below yourself.
3. Turn off **Start with Windows** in Settings, if it was on. Do this before you delete `pith.exe`: it removes the registry value.
4. Delete the Start menu shortcut, `Pith.lnk`, from the folder above. Do it while Pith is not running, or it comes back at the next start.
5. Delete the folders `%APPDATA%\Pith` and `%LOCALAPPDATA%\Pith`.
6. Delete `pith.exe`, or the folder you unpacked the portable zip into (with its `data` folder, if it is a portable copy). If you picked another Models folder, delete it too.

### In one step

In PowerShell, with Pith quit. This deletes your settings, stats and downloaded models for good:

```
Stop-Process -Name pith -ErrorAction SilentlyContinue
Remove-ItemProperty -Path HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name Pith -ErrorAction SilentlyContinue
Remove-Item "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Pith.lnk" -ErrorAction SilentlyContinue
Remove-Item "$env:APPDATA\Pith" -Recurse -ErrorAction SilentlyContinue
Remove-Item "$env:LOCALAPPDATA\Pith" -Recurse -ErrorAction SilentlyContinue
```

Then delete `pith.exe`.

If Pith could not delete everything because another program still had a file open, it tells you which files are left. Close that program and delete them yourself.

## Linux

What Pith writes. The paths below are the defaults. Pith follows `XDG_CONFIG_HOME` and `XDG_DATA_HOME` if you set them.

| What | Where |
|---|---|
| Settings | `~/.config/pith/config.toml` |
| Models, `pith.log`, `style.toml` (only if you turned on `style_memory`) and a small `onboarded` file | `~/.local/share/pith/` |
| Start at login | `~/.config/autostart/pith.desktop`. It exists only if you turned on Start at login in the tray. |
| Install script only | `~/.local/bin/pith`, `~/.local/share/applications/pith.desktop`, `~/.local/share/icons/hicolor/scalable/apps/pith.svg` |
| Desktop accessibility switch | Only if you started Pith with `--allow-accessibility`, which turns accessibility on for the session. Pith turns it back off when it quits normally. |

Pith writes nothing else, and it does not need root.

1. Quit Pith from the tray, or with Ctrl+C in the terminal that started it. A normal quit, `SIGINT` or `SIGTERM`, turns the accessibility switch back off. If Pith was killed hard, the switch can stay on. Turn it off in your desktop's accessibility settings, or run `busctl --user set-property org.a11y.Bus /org/a11y/bus org.a11y.Status IsEnabled b false`.
2. Turn off Start at login in the tray, or delete `~/.config/autostart/pith.desktop`.
3. Delete the folders. This removes your settings, the learned sentences and the downloaded models:

```
rm -r ~/.config/pith ~/.local/share/pith
rm -f ~/.config/autostart/pith.desktop
```

4. Remove the program the way you installed it:
   - install script: `curl -fsSL https://github.com/kunalgoesbyken/pith/releases/latest/download/install.sh | sh -s -- --uninstall` removes `~/.local/bin/pith`, the app menu entry, the icon and a Start at login entry that points at it
   - deb: `sudo apt remove pith`
   - AUR: `sudo pacman -R pith-bin`
   - AppImage or tarball: delete the file or the folder you unpacked

Linux has no Delete model and data button yet, so the folders are removed by hand.
