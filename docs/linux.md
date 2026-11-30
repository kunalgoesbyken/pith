# Linux (X11, experimental)

Run `pith --allow-accessibility` in an X11 session. It refuses to start in a Wayland session. Desktop accessibility must be on; the flag switches it on for the session and `SIGINT` or `SIGTERM` (Ctrl+C, a kill, a logout) restores it. A process that is killed hard leaves it on.

> **X11 only.** Pith refuses to start in a Wayland session, and a growing number of current desktops no longer ship an X11 session. Run `echo $XDG_SESSION_TYPE` first; it must print `x11`. If it prints `wayland`, none of the packages below will work until you log in to an X11 session.

## Install

The quickest way, with no sudo:

```sh
curl -fsSL https://github.com/kunalgoesbyken/pith/releases/latest/download/install.sh | sh
```

It downloads the tarball of the latest release, checks it against `SHA256SUMS`, and installs `pith` to `~/.local/bin`, a Pith entry to your app menu and its icon (under `$XDG_BIN_HOME` and `$XDG_DATA_HOME` if you set them). Run the same command again to update. To remove it, run `curl -fsSL https://github.com/kunalgoesbyken/pith/releases/latest/download/install.sh | sh -s -- --uninstall`; that keeps your settings and the model and prints where they are. You can read the script first: it is `packaging/linux/install.sh` in this repository.

Every file is on the GitHub release, listed in `SHA256SUMS`, and each one has a build provenance attestation. Check one with `sha256sum -c --ignore-missing SHA256SUMS`. All of them are built on Ubuntu 22.04, so they run on glibc 2.35 and newer. The links below always point at the latest release. The app menu entry and the AppImage pass `--allow-accessibility` for you; from a terminal, start Pith with `pith --allow-accessibility`.

- **deb**, [`pith_amd64.deb`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith_amd64.deb), for Debian, Ubuntu, Mint and derivatives: open it with your software centre, or `sudo apt install ./pith_amd64.deb`. It depends on `at-spi2-core` and the libraries the binary links, puts `pith` in `/usr/bin` and adds a Pith entry (with an icon) to the app menu. Install a newer deb the same way to update; `sudo apt remove pith` removes it.
- **AppImage**, [`pith-x86_64.AppImage`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-x86_64.AppImage): make it executable (`chmod +x pith-x86_64.AppImage`, or Properties, then Allow executing file as program, in your file manager) and double-click it or run `./pith-x86_64.AppImage`. An AppImage mounts itself with FUSE. The runtime inside it is linked statically, so `libfuse2` is normally not needed, but the system still needs the FUSE kernel module and a `fusermount` helper. If it stops with a FUSE error, install `libfuse2` (`libfuse2t64` on Ubuntu 24.04 and newer), or run it without FUSE: `./pith-x86_64.AppImage --appimage-extract-and-run`. Start at login from the tray records where the AppImage file is, so keep it in one place (for example `~/Applications`); if you move it, open it once from the new place and the login entry follows.
- **AUR**, `pith-bin`, for Arch and derivatives: the `PKGBUILD` is in `packaging/aur/` and installs the release tarball after checking its sha256. It is not on the AUR yet; until it is, download the rendered `PKGBUILD` from a release run and build it with `makepkg -si`.
- **Tarball**, [`pith-linux-x86_64.tar.gz`](https://github.com/kunalgoesbyken/pith/releases/latest/download/pith-linux-x86_64.tar.gz): unpack and run `pith --allow-accessibility`.

## Behaviour

- **Reads text** through AT-SPI from the focused field only. The accessibility bus delivers focus, caret and selection events from every app, but they carry object references and no text; Pith never asks any other field for its text.
- **Captures the accept keys and Esc** with an X key grab only while a suggestion is shown, plus the force-suggestion chord while a field Pith may read is focused. A key it does not act on is handed back to the app unchanged; if Pith does not answer within 150 ms the key goes to the app.
- **Draws** the suggestion in an override-redirect window that never takes the focus or the mouse. With a compositing manager it is inline at the caret, in the field's font and colour at reduced opacity. Without one it is a pill below the caret.
- **Inserts** through the accessibility interface. It falls back to the clipboard only when the field has no editable text interface or refuses the insert. Once a field has accepted an insert Pith never pastes, even if the text cannot be confirmed; it re-reads the field once and takes whatever is there. Firefox, Thunderbird, LibreWolf and Tor Browser accept the insert call but ignore it, so Pith pastes in them from the start. Before either path Pith checks that the focused field and app are still the ones the suggestion was made for.
- **Config and data** live in `~/.config/pith/config.toml` and `~/.local/share/pith/` (the model, `pith.log` and `style.toml` when `style_memory = true`), or under `$XDG_CONFIG_HOME` and `$XDG_DATA_HOME`. `blocked_apps` and `allowed_apps` use the lower-case program name, for example `keepassxc`.
- **Tray** is a StatusNotifier item, so it shows wherever the panel implements `org.kde.StatusNotifierWatcher`. It lists the status line, the pause choices, Resume, a switch for the app you last typed in, Start at login, Open settings and Quit. On GNOME it needs the AppIndicator extension (Ubuntu ships it; Fedora and stock GNOME do not). CI exercises the item against a stand-in watcher and notification server, not against a real KDE, Xfce or GNOME panel.
- **Without a tray** (no watcher on the session bus) Pith still runs. It tries again for about 30 seconds in case the panel starts late, then says so in a desktop notice the first time, and `pith --settings`, or simply starting `pith` again, reaches the running instance, opens the settings file and shows the current status as a notice.
- **One instance per session**: Pith owns `org.pith.Pith` on the session bus. A second launch asks the running instance to open its settings and exits.
- **Settings** has no window yet. Open settings opens `config.toml` with `xdg-open` (it is created with the defaults first if it is missing). Edits to the file apply the next time Pith starts; pausing and the per-app switch from the tray apply at once and are saved.
- **Start at login** writes or removes `~/.config/autostart/pith.desktop` (under `$XDG_CONFIG_HOME`), with the path of the running binary and `--allow-accessibility` if you started with it. While the file exists Pith checks it at each start. If the program in its `Exec=` line has moved, Pith swaps in the new path and keeps your arguments, your edits and every other line. A file it cannot read is never overwritten, and an entry the desktop has disabled (`Hidden=true` or `X-GNOME-Autostart-enabled=false`) stays off.
- **Notices** go through `org.freedesktop.Notifications`: first run, a model that fails to load, and the status when there is no tray.
- **Build** with `cargo build --release -p pith`. CI runs the end-to-end suite on Xvfb with GTK 3 and Firefox.

Which app is behind a window comes from the process that owns it. Programs run by an interpreter or a sandbox are named as follows, and Pith reads nothing from a window it cannot name:

- Python, Perl, Ruby, Node, Mono, .NET, shell scripts: the script or assembly name, after skipping the interpreter's own options and their values. An option Pith does not know, `-c`, `-m`, `-e`, and a generic entry name (`main`, `app`, `index`, `__main__`, `run`, `start`, `server`, `cli`) give no name, so nothing is read.
- Java: only `-jar` gives a name; a main class does not, so nothing is read.
- Flatpak and Snap: the full application id (`FLATPAK_ID`, or `snap.<name>` for `SNAP_NAME`), matched through a table of known ids such as `org.keepassxc.KeePassXC` to `keepassxc`. An id that is not in the table is off by default. Pith writes it to `pith.log` once; put that exact id in `allowed_apps` to turn it on. Blocked apps and password fields never have their window title read either.
- Apps seen only through the sandbox bridge (`bwrap`, `flatpak-spawn`, `xdg-dbus-proxy`) have no name, so nothing is read.
- A shared Electron binary opening an `.asar` has no name, so nothing is read. An Electron app that ships its own executable is named after it.

Known gaps:

- No settings window yet (Phase 2); no battery-saver pause, and no rival-tool detection on Linux.
- GTK 4 does not report the caret position, so there is no placement in GTK 4 fields.
- The inline ghost wraps against the monitor, not the field.
