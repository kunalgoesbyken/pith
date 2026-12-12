# Linux (X11 and Wayland, experimental)

Run `pith --allow-accessibility` in an X11 session, or in a Wayland session on GNOME, KDE Plasma, sway or Hyprland. Under any other Wayland compositor it refuses to start and says what is missing. On GNOME, run `pith --install-gnome-extension` once first (see [GNOME](#gnome)). Desktop accessibility must be on; the flag switches it on for the session and `SIGINT` or `SIGTERM` (Ctrl+C, a kill, a logout) restores it. A process that is killed hard leaves it on.

> **Wayland: GNOME, KDE Plasma, sway and Hyprland.** Run `echo $XDG_SESSION_TYPE`. If it prints `x11`, everything below applies as written. If it prints `wayland`, Pith works only on a compositor that offers the protocols listed in [Wayland](#wayland) and that Pith can drive, which today means KDE Plasma (KWin), sway, Hyprland and GNOME with Pith's GNOME Shell extension. On the rest it refuses to start and names what the compositor lacks.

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
- **Build** with `cargo build --release -p pith`. CI runs the end-to-end suite on Xvfb with GTK 3 and Firefox, and a Wayland suite on a headless sway (see [Wayland](#wayland)).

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

## Wayland

Wayland has no global key grab, no way to ask where another app's caret is and no override-redirect window, so each of those is done differently. The X11 path above is unchanged.

**What Pith needs.** At start it reads the compositor's registry and refuses, naming each missing interface, unless these are all there: `wl_compositor`, `wl_shm`, `wl_seat`, `zwlr_layer_shell_v1` and `zxdg_output_manager_v1`. It also needs a compositor it can query for the focused window and bind keys through, which is sway (`SWAYSOCK`), Hyprland (`HYPRLAND_INSTANCE_SIGNATURE`) or KDE Plasma (`org.kde.KWin` on the session bus). GNOME's Mutter has no layer-shell and offers an ordinary app no way to take a key only while a suggestion shows, so on GNOME those three jobs are done by Pith's own GNOME Shell extension instead (see [GNOME](#gnome)), and `zwlr_layer_shell_v1` is not required there. niri, river and labwc offer the protocols but have no runtime way to bind a key or read the focused window, so they are refused too, with a message saying so.

**Caret.** AT-SPI on Wayland reports positions relative to the app window, because a client cannot know where its window is. Pith asks the compositor for the focused window's rectangle and adds it. If the compositor cannot say where the window is, Pith gets no caret position from the field instead of a wrong one. GTK 4 does not report a caret rectangle, as on X11; there the suggestion appears below the field.

**Accept keys.** Pith binds the accept keys and Esc in the compositor, through `bindsym` on sway and `keyword bind` on Hyprland, only while a suggestion is shown, and removes them as soon as it is hidden. The bound key runs `dbus-send` against Pith's own `org.pith.Pith` name, so `dbus-send` must be installed. A key Pith does not act on, or does not answer within 150 ms, is removed from the binding and sent again to the focused app through a virtual keyboard, then bound again. This is the least intrusive choice that needs no extra permission: it does not put Pith on the input group (evdev), does not take the input-method slot that fcitx5 and ibus use, and does not leave Tab bound while nothing is suggested. The cost is one `dbus-send` process per accepted key, and a brief unbind during the pass-through. A key bound by the compositor cannot be told apart from a typed one by the app, so there is no fallback that grabs without a bind.

**Overlay.** The suggestion is a layer-shell surface on the overlay layer with no keyboard focus and an empty input region, placed at the caret by its margins from the top-left of the output under the caret. Its colour is not sampled from the screen yet, so it uses the default tone.

**Insert.** Through the accessibility interface, as on X11. There is no clipboard fallback on Wayland yet: a field that refuses the insert (Firefox, Thunderbird, LibreWolf and Tor Browser accept the call and ignore it) gets no insert.

**Not covered.** Fractional and HiDPI scaling are drawn at 1x. A real Hyprland session has not been run: Hyprland's IPC is written from its documentation and has not been exercised by any test, and whether a layer surface stays above a fullscreen window there (Hyprland issue 5399 is about input-method popups) is untested. If you run Hyprland, `~/.local/share/pith/pith.log` is the first thing to attach to an issue.

**What CI proves.** A Wayland job starts a headless sway (`WLR_BACKENDS=headless`, pixman) with a GTK 3 text view. It checks that Pith refuses on a headless weston that lacks layer-shell and virtual-keyboard, and names them; that it starts on sway; that the caret it reads from the field lies inside the window's rectangle even when the window is not at the screen origin; that the overlay draws above a normal and a fullscreen window (compared with `grim` screenshots); and that a bound Tab reaches Pith and is either consumed or handed back to the app typed through a virtual keyboard. It does not run the model, a tray or Hyprland.

### KDE Plasma

**Overlay.** KWin offers layer-shell, so the suggestion is drawn exactly as on sway.

**Accept keys.** Pith registers each key with KDE's global shortcut service (`org.kde.kglobalaccel`, component `pith`) only while a suggestion is shown, and unregisters it as soon as it is hidden. The service sends a `globalShortcutPressed` signal, which Pith turns into the same key press the sway path gets from `dbus-send`. A key Pith does not act on is unregistered, sent to the app and registered again. KDE has no virtual keyboard for ordinary apps, so Pith sends it through the `org.freedesktop.portal.RemoteDesktop` portal, which asks you once, when Pith starts, to allow Pith to press keys and remembers the answer. Until you allow it, or if the portal is missing, that key is dropped instead of passed on.

**Caret.** A small KWin script, loaded over `org.kde.KWin /Scripting` the way kdotool and xremap do, reports the active window's client rectangle to Pith whenever the active window or its geometry changes. Pith adds it to the AT-SPI caret as on sway.

**Not covered.** Plasma 5.27 uses the same calls, but only Plasma 6.3 is run in CI. A Pith that is killed hard leaves its KWin script loaded until KWin restarts; it does nothing without Pith. Fractional and HiDPI scaling are drawn at 1x. The RemoteDesktop prompt and permission storage are not exercised in CI, because the portal needs a person to answer it.

**What CI proves.** A job starts `kwin_wayland --virtual` on Debian 13 (KWin 6.3) with a GTK 3 text view and checks that Pith starts, that the focused window rectangle matches the window, that the caret it reads lies inside it, that KWin maps and configures the overlay's layer surface, and that a Tab pressed through KWin's fake-input interface reaches Pith through the shortcut service and is bound again afterwards. It does not compare pixels: the headless KWin there composites with QPainter and offers no screenshot interface, so that the overlay is drawn above other windows is shown only on sway.

### GNOME

GNOME is Wayland-only since GNOME 50 and Fedora 43, so there is no X11 session to fall back to. Mutter has no layer-shell, no virtual keyboard and no way for an ordinary app to take a key only while a suggestion shows, so Pith ships a small GNOME Shell extension (`pith@pithtype.com`, two files) that does just those jobs inside the shell.

**Setup.** Run `pith --install-gnome-extension` once. It copies `metadata.json` and `extension.js` into `~/.local/share/gnome-shell/extensions/pith@pithtype.com/`, adds the name to `enabled-extensions` in the `org.gnome.shell` settings with `gsettings` (other entries are kept) and notes it in Pith's log. Pith never does this on its own. GNOME Shell only looks for extensions when you log in, so log out and back in once, then start Pith. Until then Pith refuses to start and says so. If extensions are switched off in GNOME (`disable-user-extensions`) the command stops and says so.

**What the extension does.** It draws the suggestion Pith rendered (a bitmap, at most 4096 by 512 pixels) above windows; it takes an accept key only after Pith asks for it, which is only while a suggestion shows, and calls `org.pith.Pith.Press` when it is pressed; it types a key back to the focused app when Pith does not act on it; and it reports the focused window's client rectangle, which Pith adds to the window-relative caret from AT-SPI the same way GNOME's own magnifier does.

**Who may use it.** Only the process that owns `org.pith.Pith` on the session bus at that moment. Any other caller gets `org.freedesktop.DBus.Error.AccessDenied`. It only takes keys Pith's own settings allow (Tab, Right, Escape, function keys, or a letter, digit or Space with Ctrl, Alt or Super), it only types back a chord Pith took, it keeps at most 16 grabs, and it drops all of them and hides the overlay when Pith exits or is killed. A process of the same user that claims `org.pith.Pith` before Pith does would get that same narrow reach; such a process can already drive your apps through the accessibility bus.

**Not covered.** Only GNOME Shell 46 has been run in CI. The extension lists 45 to 51 and branches on the two API changes in that range (the Clutter backend and `St.ImageContent.set_bytes` in 48, the window rectangle in 47), but that is read from the shell sources, not run. Apps that run through Xwayland, Firefox, Chromium and Electron are not exercised on GNOME. HiDPI and fractional scaling are drawn at 1x, as on the other Wayland desktops. The overlay hides in the Overview and the key is not taken there. There is no clipboard insert on Wayland yet.

**What CI proves.** A job starts `gnome-shell --headless --wayland` (GNOME Shell 46 on Ubuntu 24.04). It checks that the install command writes the files and merges the settings without duplicates, that it does nothing while extensions are off and nothing without the flag, that after a restart of the shell the extension loads, that a second D-Bus connection is denied every method, that the owner is served, that unsafe key requests are refused, that the focused window rectangle matches the window, that the overlay's pixels appear in a shell screenshot at the requested place, and, with the real Pith key code, that a Tab sent through the shell's remote-desktop input reaches Pith, is kept from the stage when Pith consumes it, is handed back to the stage when Pith does not act on it, is grabbed again afterwards, and comes back when Pith is killed. It does not read a text field: a headless Mutter gives Wayland clients a seat with no keyboard, so a GTK window never gets focus there. The field and caret code is the same AT-SPI reader that the sway job runs, and the window rectangle it adds on GNOME is the one checked above. The key hand-back is checked at the shell's stage, not inside an app.
