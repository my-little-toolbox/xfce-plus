<p align="center">
  <img src="logo.png" alt="XFCE Plus!" width="271">
</p>

# XFCE Plus!

A replica of the Windows 98 "Desktop Themes" control panel, for XFCE on X11.

## Status

The interface and the preview work. OK and Apply set the **colors** (GTK 2/3
widgets, window borders and title bars), the **wallpaper**, the **icons**, the
**mouse pointers**, the **sounds** and, for some themes, the **screen saver**
(see [Screen savers](#screen-savers)). Sounds can be heard in the "Pointers, Sounds, etc..." window, through
`pw-play` (PipeWire) or `paplay` (PulseAudio). The other settings (fonts, sizes)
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
- `~/.local/share/xfce-plus`: copy of the wallpaper, shown on every monitor, and
  of the screen savers with the program that plays them;
- `~/.local/share/applications/screensavers/xfce-plus-*.desktop`: entries of the
  screen savers in the list of xfce4-screensaver;
- `/usr/libexec/xfce4-screensaver/xfce-plus-saver` (the folder depends on the
  system): the same program, where xfce4-screensaver accepts to run it.

Folders of these names not created by this application are never replaced.

"Clean Up..." deletes all of the above and goes back to the settings found
before the first change, saved in `~/.local/share/xfce-plus/restore.sh`. A
setting that still refers to a deleted file goes back to the default of the
system. The themes in `~/.config/xfce-plus` are kept.

The GTK and xfwm4 theme is built from `assets/gtk-theme`, a template derived from
[Redmond97 SE](https://codeberg.org/Sliver_X/Redmond97-SE): see
[Credits](#credits) and [License](#license).

Known limits:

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

Themes are only read, in memory. Original themes may be protected by copyright:
none is distributed here.

Some Plus! 98 wallpapers are web pages, which cannot be rendered here: a PNG
picture of the page, with the same name, is expected next to it.

Packs made for Windows 7 all carry the same default Aero colors and fonts. The
preview replaces them with the classic gray palette, tinted with the window
color of the pack.

## Screen savers

Screen savers (`.scr`) are Windows programs, and are never run. Those of these
themes are played by `xfce-plus-saver`, written from scratch:

- Baseball, Dangerous Creatures, Inside your Computer, Jungle, Leonardo da Vinci,
  Mystery, Nature, Space, Sports, The Golden Era, Travel and Underwater: it only
  reads the pictures and movements in the `.dll` of the same name;
- "Blocks", in Windows 95, More Windows 95, Windows 98 and More Windows: cubes
  that show the wallpaper of the theme pile up;
- "Lens", in Science and The 60's USA: a glass sphere bounces in front of the
  wallpaper of the theme;
- Corbis Photography, Fashion, Horror Channel and World Traveler: the pictures of
  the theme follow each other, every 20 seconds;
- Cathy, Doonesbury, FoxTrot, Garfield, Peanuts, PhotoDisc and Windows 98 (high
  color): it only reads the pictures in the `.scr` itself;
- Cityscape: pieces of the wallpaper of the theme leave their places and move as
  tents, prisms and cubes;
- Architecture, Falling Leaves, Geometry, Jazz, Rock-n-Roll and Science Fiction:
  copies of small objects make shapes that never stop moving. It reads the scene,
  the objects and the pictures in the folder of the theme.

The originals of "Blocks" and "Lens" could also change the current screen, and the
one of Cityscape always does. All but the first ones had options: only the
default ones are there. For the other themes, the box is disabled and the preview
shows a star field.

Baseball, Dangerous Creatures, Garfield, Inside your Computer, Jungle, Mystery,
Space, Sports, The Golden Era and Underwater have sounds. They are off unless "Play
its sounds" is checked, which counts for all the screen savers that are installed
and for the preview. They need `pw-play` or `paplay`, are also heard when the
screen is locked, and come from a single monitor. The files of Leonardo da Vinci and
Nature hold sounds that the originals never play.

Applying one adds all those of the library to the list of the screen saver of the
desktop, with names that start with "XFCE Plus!", and selects the one of the
theme. The delay and the lock are left alone. Another one can then be picked in
the settings of:

- **xfce4-screensaver**. It only runs programs of a few system folders, so the
  password of an administrator is asked (`pkexec`) to install `xfce-plus-saver`,
  again when a new version changes it, and to delete it in "Clean Up...";
- **XScreenSaver**, if it is running. `~/.xscreensaver` is changed, and put back
  by "Clean Up...".

## Code

- `src/app.rs`: main window
- `src/ui/`: Windows 98 controls, text rendering, preview and dialogs
- `src/parse/`: `.themepack` and `.theme` files, metrics, icons and pointers
- `src/xfce/`: generated GTK theme and XFCE settings
- `src/saver/`, `src/bin/xfce-plus-saver.rs`: player of the screen savers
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

## Credits

The look of the desktop relies heavily on
[**Redmond97 SE**](https://codeberg.org/Sliver_X/Redmond97-SE), by Sliver X and
contributors: the template in `assets/gtk-theme` (GTK 2, 3 and 4 styles, pictures
of the widgets, xfwm4 window borders) is a modified copy of its sources.

Redmond97 SE credits in turn, for the themes:

- [Redmond97](https://github.com/matthewmx86/Redmond97) by matthewmx86, the
  original GTK 2, GTK 3 and xfwm4 theme that it is a fork of;
- [Greymond](https://github.com/parhelion22/xfce-theme-greymond) by parhelion22,
  for parts of the GTK 4 style;
- Gymnasiast, jpalaciosdev and Dejweed, for fixes and code.

These three projects are published under the GNU GPL version 3.

Changes made here to the files of Redmond97 SE, since December 2026:

- colors replaced with placeholders, filled in from the applied theme;
- pictures converted to a palette, so that they can be recolored;
- title bars redrawn with the gradient of the applied theme;
- styles adjusted, notably for menus, combo boxes, entries, window decorations
  and XFCE components.

This is not an official version of Redmond97 SE: please report problems with
XFCE Plus! here, not to the authors above.

## License

Copyright (C) 2026 Damien Martin, for XFCE Plus!. The files derived from
Redmond97 SE remain under the copyright of their respective authors.

This program is free software: you can redistribute it and/or modify it under
the terms of the GNU General Public License, version 3, as published by the Free
Software Foundation.

This program is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A
PARTICULAR PURPOSE. See the GNU General Public License in [`LICENSE`](LICENSE)
for more details.

This license follows from that of Redmond97 SE, whose files are built into the
program. The generated theme, `~/.themes/xfce-plus`, is derived from them too: it
comes with a copy of the GPL, which applies if you share it.

The source code of each release is the tag of the same number in
[this repository](https://github.com/my-little-toolbox/xfce-plus). The licenses
of the dependencies are in the AppImage, in `usr/share/licenses`.

## Trademarks

XFCE Plus! is an independent project, neither affiliated with nor endorsed by
Microsoft or the Xfce project. Microsoft and Windows are trademarks of the
Microsoft group of companies. Other names belong to their respective owners.
