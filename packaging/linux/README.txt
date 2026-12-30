VerseLink @VERSION@ - Linux (64-bit)
=================================================

Install on Arch (recommended)
  Put PKGBUILD and VerseLink-@VERSION@-linux-x86_64.tar.gz in one folder, open a
  terminal there and run:   makepkg -si
  Then start "VerseLink" from your app menu. To remove: sudo pacman -R sc-telemetry-dashboard-bin

Or the AppImage (no install)
  chmod +x VerseLink-@VERSION@-x86_64.AppImage
  ./VerseLink-@VERSION@-x86_64.AppImage
  (No FUSE on your system? Add --appimage-extract-and-run.)

Connect to the game
  1. In Star Citizen: Options > Comms, FOIP, VR & Head Tracking. Set Game Telemetry to Yes (and Game
     Telemetry Actions to Yes for the control buttons), then click Game Telemetry Passphrase to copy it.
  2. Paste it into the app. The game runs under Wine or Proton, the app runs on Linux itself: they
     share 127.0.0.1, so there is nothing to set up. Don't run the app in the Wine prefix.
  Tick "Remember on this PC" when you paste it, and the app connects by itself from then on (new in
  0.4.144). It is saved encrypted for your Linux account, never as plain text; that needs systemd 256
  or newer, which Arch has. "Forget saved passphrase" is on the About page. If you regenerate the
  passphrase in the game, paste the new one.

Overlays over the game, one monitor
  1. In the app open Overlays and tick "Show over the game" on the ones you want.
  2. Press Ctrl+Shift+O to unlock them, drag them (or drag the right or bottom edge to resize), and
     press it again to lock. Do this while the game shows a mouse pointer (for example the Esc menu).
     Locked overlays let every click through to the game.

  Desktop                                   Overlay            Game window mode
  KDE Plasma, Hyprland, Sway, niri, COSMIC  layer-shell        Fullscreen or Borderless
  GNOME                                     X11 window         Borderless advised
  Any X11 desktop with a compositor         X11 window         Borderless advised
  Steam Deck gaming mode, gamescope as the whole session: not possible.
  Gamescope in a window on a normal desktop: the overlay goes over the gamescope window.

  Tested with a fullscreen Windows program under Wine, not with Star Citizen itself: KDE Plasma's
  KWin 5.27, GNOME's Mutter 46 and Sway. Window order also checked on KWin 6.8. Hyprland, niri and
  COSMIC use the same method but weren't tested.
  - X11 without a compositor (plain i3, openbox): run picom, or the overlays have a black background.
  - KDE on X11: turn off "Allow applications to block compositing" in Display settings.
  - Ctrl+Shift+O or push-to-talk (F9) does nothing in game? That is expected with Wine's experimental
    Wayland mode. In your desktop's keyboard shortcuts set keys that run:
        sc-telemetry-dashboard --move-overlays      unlock or lock the overlays
        sc-telemetry-dashboard --overlays           show or hide them
        sc-telemetry-dashboard --talk               push-to-talk
    With the AppImage, use its full path instead of "sc-telemetry-dashboard".
    Hyprland:  bind = CTRL SHIFT, O, exec, sc-telemetry-dashboard --move-overlays
  - Overlays under the game anyway? Start the app with:  GDK_BACKEND=x11 sc-telemetry-dashboard

Voice
  On the Copilot page press "Download voice" and "Download recogniser" once. Push-to-talk is F9.
  With PipeWire install pipewire-alsa for sound.

Optional local AI
  Copilot page: download the engine and one model there. It runs on this PC only. On a graphics card
  it needs Vulkan (vulkan-icd-loader and your card's Vulkan driver); on the processor it needs neither.

Video next to black box replays
  Use OBS (Replay Buffer) or GPU Screen Recorder and let it save in your Videos folder, or set the
  folder in the Gallery's black box settings.

  The Arch package plays the video in the app if gst-libav is installed. The AppImage can't play H.264 or
  AAC: there the replay shows its numbers, and a button opens the video in your own player.

Your own music (Copilot page)
  Press "Add folder or file" and type where it is, for example /home/you/Music. The AppImage plays MP3,
  FLAC, OGG, Opus and WAV. M4A and AAC need the Arch package with gst-libav.

Coming from 0.4.79 (then called SC Telemetry Dashboard)?
  Install this over it. Settings, saved places and downloaded voices are kept, and the command is
  still sc-telemetry-dashboard.

Good to know
  - Closing the window keeps the app running for the overlays. Start it again to get the window back;
    quit from the tray icon or with:  sc-telemetry-dashboard --quit
  - "Keep on top" for the main window does nothing on Wayland; the overlays don't need it.
  - The Boost page is for Windows only. Feral GameMode does a similar job on Linux.
  - Updates, AppImage: put the new VerseLink AppImage in your Downloads folder, then in the app open
    About > Version and updates > Look for updates > Install. It replaces the file you started, under
    the same name, and restarts. Nothing is installed unless you press the button.
  - Updates, Arch package: install the new package with makepkg -si.
  - Settings, saved places, overlays and downloaded voices are kept with every update.
  - Blank window? Try:  WEBKIT_DISABLE_DMABUF_RENDERER=1 sc-telemetry-dashboard
  - Settings: ~/.config and ~/.local/share/sc-telemetry-dashboard

Support and privacy contact
  For help, bug reports or questions about your data, contact TCF on Discord:
  https://discord.gg/vxsgeQX8D
  Never post your Game Telemetry passphrase there. Nobody needs it to help you.

Fan-made and non-commercial, not affiliated with Cloud Imperium Games. Made by TCF.
Uses the Star Citizen Telemetry SDK under the Star Citizen Developer Terms (included).
