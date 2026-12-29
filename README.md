# Desktop Themes for XFCE

A replica of the Windows 98 "Desktop Themes" control panel, for XFCE on X11.
See `CAHIER_DES_CHARGES.md` for the full specification (in French).

## Status

The interface and the preview work. OK and Apply set the **colors** (GTK 2/3
widgets, window borders and title bars), the **wallpaper**, the **icons**, the
**mouse pointers** and the **sounds**. Sounds can be heard in the "Pointers, Sounds, etc..." window, through
`pw-play` (PipeWire) or `paplay` (PulseAudio). The other settings (screen saver, fonts, sizes)
are disabled, and neither Save As, Delete nor "Other..." work yet. The "Current
XFCE settings" entry only knows the colors, if they were set by this
application.

## Applying

Labels of desktop icons take the background color of the theme, as in Windows.

Every theme is applied through the same few folders, rewritten each time.
Running programs follow without a restart:

- `~/.themes/xfce-plus`: GTK and xfwm4 theme;
- `~/.icons/xfce-plus` and `~/.icons/xfce-plus-cursors`: what the theme does not
  provide comes from the icon and pointer themes used before;
- `~/.local/share/sounds/xfce-plus`: sounds, converted for libcanberra. GTK 3
  programs play them once `canberra-gtk-module` is loaded, which Apply sets up
  in `/Gtk/Modules`. The package `libcanberra-gtk3-module` must be installed;
- `~/.config/autostart/xfce-plus-login.desktop` and `xfce-plus-logout.desktop`:
  sounds of the start and end of the session;
- `~/.local/share/xfce-plus`: copy of the wallpaper, shown on every monitor.

Folders of these names not created by this application are never replaced.

"Clean Up..." deletes all of the above and goes back to the settings found
before the first change, saved in `~/.local/share/xfce-plus/restore.sh`. A
setting that still refers to a deleted file goes back to the default of the
system. The themes in `~/.config/xfce-plus` are kept.

The GTK theme is built from `assets/gtk-theme`, a template derived from the
"Redmond97 SE" themes, under the GNU GPL version 3 (see
`assets/gtk-theme/text/LICENSE`). Distributing this application must therefore
respect the GPL.

Known limits:

- xfwm4 cannot stretch the gradient of title bars: it spans the width of the
  screen, so that smaller windows only show its beginning;
- wallpapers fill the screen without distortion, which crops 4:3 pictures;
- XFCE never signals that the trash was emptied nor that a program crashed:
  these two sounds are installed, but nothing plays them;
- only GTK 3 programs play the sounds of their windows, menus and dialogs;
- GTK 4 programs using libadwaita ignore themes.

## Install

Download the AppImage from the
[releases](https://github.com/my-little-toolbox/xfce-plus/releases), put it where
it should stay (`~/Applications` for instance), make it executable and start it.
It needs an x86_64 system with glibc 2.34 or newer: Debian 12, Ubuntu 22.04 and
later.

At startup, the AppImage registers itself if this is not already done: icon,
applications menu, and "Personal" section of the XFCE settings manager. It writes
two files in `~/.local/share`:

- `applications/xfce-plus.desktop`
- `icons/hicolor/scalable/apps/xfce-plus.svg`

They follow the last AppImage started, so a new version only has to be started
once. A launcher of this name written by something else is never replaced. To
uninstall, delete the AppImage and these two files.

## Build and run

```bash
cargo run --release
```

Requires Rust, a C compiler (FreeType is built from source), fontconfig and
xfconf-query.
Text uses the installed fonts closest to those of Windows 98.

The interface is in English, or in French on a French system. To force one:

```bash
LC_ALL=C cargo run --release
```

## Themes

Put themes in `~/.config/xfce-plus`; they are listed at startup:

- a folder with a Windows 95/98 `.theme` file and the files it refers to. An
  optional `Fonts` folder inside holds the fonts of the theme;
- or a `.themepack` file.

Screen savers (`.scr`) are Windows programs: they may be kept in the folder of
their theme but are neither run nor read.

Themes are only read, in memory. Original themes may be protected by copyright:
none is distributed here.

Some Plus! 98 wallpapers are web pages, which cannot be rendered here: a PNG
picture of the page, with the same name, is expected next to it.

Packs made for Windows 7 all carry the same default Aero colors and fonts. The
preview replaces them with the classic gray palette, tinted with the window
color of the pack.

## Code

- `src/app.rs`: main window
- `src/ui/`: Windows 98 controls, text rendering, preview and dialogs
- `src/parse/`: `.themepack` and `.theme` files, metrics, icons and pointers
- `src/xfce/`: generated GTK theme and XFCE settings
- `src/register.rs`: adds the AppImage to the menu and settings of XFCE
- `src/library.rs`: list of installed themes and background loading
- `src/demo.rs`, `src/art.rs`: generated content
- `packaging/`: AppImage, launcher and licenses of the dependencies
- `assets/locales/`: translations
- `assets/gtk-theme/`: template of the generated theme

## Tests

```bash
cargo test
```

To also check every theme installed on this machine:

```bash
cargo test -- --ignored --nocapture
```

## Release

The AppImage is built in a container, and only needs Docker. The result is in
`target/package`:

```bash
packaging/linux/appimage/package.sh
```

To publish a version, set it in `Cargo.toml`, commit, then push the tag of the
same number (`v0.1.0`): the Release workflow builds the AppImage and publishes it
on GitHub.

## License

GNU GPL version 3 (see `LICENSE`). The licenses of the dependencies are in the
AppImage, in `usr/share/licenses`.
