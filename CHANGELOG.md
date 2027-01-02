# Changelog

Each release is published as packages and, shortly after, as install images. Updates arrive through `apt upgrade` or `pacman -Syu`.

## 0.2.6 — 2027-01-02

More window options in Settings, and a Theme app that changes nothing until you press Apply.

### Upgrading

- **From any 0.2 version:** `sudo apt upgrade` or `pacman -Syu`. From 0.2.4 or older, read the notes of the versions in between too.
- **Log out and back in after the upgrade.** Several of the changes below start at that login.
- **On the login screen, the session is now called "Swaydesk"** instead of "Sway Desktop". The session you had chosen stays chosen.

### New

- **A Windows panel in Settings:** automatic tiling, borders, gaps, the opacity of the apps' windows, focus that follows the mouse, and the key that moves windows with the mouse. It replaces the Sway entry, shares its values with Sway Tweaks, and has a button that opens Sway Tweaks when it's installed.
- **Caps Lock and Compose in Settings.** The Keyboard panel chooses what Caps Lock does and which key is Compose.
- **The window layout shows on the screen when a shortcut changes it**, with a small drawing and its name, where the volume appears.
- **With WezTerm turned on in the Theme app, its tabs follow the theme too.** WezTerm's default tab bar needs one more line in your `wezterm.lua`, which the Theme app shows.

### Changed

- **Everything in the Theme app waits for Apply**, including the cursor size, the components, the outside apps and the SwayFX effects. Settings' Appearance panel works the same way.
- **Settings and the Theme app open at once.** With many themes installed, they took up to 2 seconds. Settings now opens on the Desktop panel.
- **The launcher follows the opacity you choose for the components**, and the screen behind it dims before it appears, not after.

### Fixed

- **In Mixed, texts and icons no longer turn dark on a dark background.** It happened with some light GTK themes, such as Mint-Y. The login screen has the same fix, and so does the lock screen, except on Debian 13; both in every mode.
- **The app grid no longer opens after you use the mouse with Super** on a window or on the desktop.
- **On Debian 13, a notification comes back after all monitors go off at the same time.** The first time after logging in, it only stayed in the notification center.
- **A save cut short no longer changes your settings at the next login.** If Settings, Displays or the Theme app stopped while saving, it left behind a file that Sway loaded over the right one. Files left by earlier versions go away at the next login.

### Known limitations

- **With one notification already on the screen, the first click on another that arrives under a resting pointer can still go to the window underneath.** Moving the pointer a little first avoids it.
- **After a monitor goes off and on with a menu, popup or the window switcher open, sometimes no window has the keyboard.** Click a window; if that isn't enough, switch to another workspace and back. This isn't new.
- **With the fcitx5 input method running, holding Alt+Tab shows no window card, and pressing Tab again doesn't reach a third window.** A single Alt+Tab still goes to the previous window. Our Debian 13 and Arch ISOs turn fcitx5 on. With the packages, it only runs if you set it up or, on Arch, if the `fcitx5` package is installed. This isn't new. To avoid it, turn fcitx5 off: under `[enabled]` in `~/.config/swaydesk/config.toml`, set `input_method = false`. On Arch, also run the command below, which turns fcitx5 off only in Swaydesk: other desktops stay as they are. Then log out and back in. Without fcitx5, `'` and then `c` can give `ć` instead of `ç` in Chromium and Electron apps.

  ```bash
  sh -c 'f=~/.config/autostart/org.fcitx.Fcitx5.desktop; src=/etc/xdg/autostart/org.fcitx.Fcitx5.desktop
  [ ! -e "$src" ] || [ -e "$f" ] || { mkdir -p ~/.config/autostart && sed "/^\[Desktop Entry\]\$/a NotShowIn=sway;" "$src" > "$f"; }'
  ```

  If that file already exists, the command leaves it alone: add the line `NotShowIn=sway;` to it, under `[Desktop Entry]`. If you ran the command that these notes gave before, which turned fcitx5 off in every desktop, delete the file it created, `~/.config/autostart/org.fcitx.Fcitx5.desktop`, and run this one.

- **On Debian 13 without fcitx5 running, after a monitor goes off and on with the window switcher open, sometimes the next Alt+Tab shows its card for only about a second and doesn't change windows**, even with Alt still pressed. It happens when no window has the keyboard. The keyboard goes back to the window you were using, and the Alt+Tab after that works normally. This isn't new.
- **In Settings, a change in the Keyboard panel may not apply at once, even though the panel says it does.** This happens when your Sway config has a block only for that keyboard (`input "…"`) and no `input type:keyboard`. The choice is saved: run `swaymsg reload` in a terminal, or log out and back in. This isn't new, but it also affects the new Caps Lock and Compose options.
- **Sway itself can crash when a monitor is connected again, which ends the session.** One case we know: the monitor you are using goes away while it shows only a sticky floating window (such as picture-in-picture), and the other monitor has a full-screen window. It's a bug in Sway (1.10.1, 1.11 and 1.12), also without Swaydesk. In that case, click the full-screen window before disconnecting the monitor.
- **On Debian 13 with KDE also installed, the Swaydesk session opens with a white window covering the workspace.** It belongs to KDE's `xwaylandvideobridge`, which starts by itself at login. Closing the window works until the next login. To stop it from opening in Swaydesk and keep it in KDE, run the command below, then log out and back in. This isn't new.

  ```bash
  mkdir -p ~/.config/autostart && sed '/^\[Desktop Entry\]/a OnlyShowIn=KDE;' /etc/xdg/autostart/org.kde.xwaylandvideobridge.desktop > ~/.config/autostart/org.kde.xwaylandvideobridge.desktop
  ```

- **Main and stack: if a window closes with the screen locked, just after the monitor in use goes off, the keyboard can be on the other monitor when you come back.** Click the window you were using. This isn't new.
- **Main and stack: in a workspace that Sway keeps in rows, closing the window in use can give the keyboard to a tiled window instead of the floating one you used before.** Click the floating window. This isn't new.
- **The app grid can still open when you release Super** after a Super+click on the bar, the dock or a menu, or after a shortcut of your own with Super and a mouse button, if nothing changed on the screen.
- **A WezTerm that is already open shows the new colors only after Ctrl+Shift+R.**
- **Only Swaydesk's own windows, its launcher and its region selection close when the screen locks.** Menus of other programs, other launchers and a lock command of your own aren't covered.
- **The tray doesn't draw XPM, TIFF, TGA or PNM icons.**
- **With Light, a nearly white icon from a theme other than Papirus, or sent as an image file, can be hard to see in the bar or in a notification.**
- **With a light GTK theme whose background color can't be read from its files, the components stay dark in Light.**
- **On Ubuntu 26.04 and Debian 13, an update of the `gdm3` package can bring GDM back as the login screen.** You can still log in: choose "Swaydesk" in GDM's session list. The README, under "The Swaydesk login screen", has the commands to get ours back or to stay with GDM.

## 0.2.5 — 2026-12-28

Light components for a light theme, and a main-and-stack arrangement that keeps up with you.

### Upgrading

- **From any 0.2 version:** `sudo apt upgrade` or `pacman -Syu`. From 0.2.3 or older, read the notes of the versions in between too.
- **Log out and back in after the upgrade.** Light, and the changes to notifications and to the main-and-stack arrangement, start at that login.
- **If you already use a light theme, nothing changes by itself.** You start in Mixed, which looks as before.

### New

- **Light, Mixed and Dark in the Theme app.** With Light, the bar, tray, popups, menus, dock and app grid are light too. After that first login, switching doesn't restart the session. Mixed keeps them dark with light windows, as light themes looked until now. The lock and login screens stay dark in all three.
- **A new layout for the Theme app.** A drawing of the desktop shows the theme, the style and the color before you apply them, with cards for Light, Mixed and Dark and a small picture of each theme. The main accent colors are in one row; "More colors" has the rest and a field to type your own. The cursor size, the Components switches, the apps from outside and the SwayFX effects still apply at once. The app also fits a narrow window.
- **A new folder color reaches the dock and the open apps without a new login.** On Debian 13, a Files window that is already open can keep the old color until you open another or switch workspaces.

### Fixed

- **One click closes a notification that appears under a resting pointer.** Until now the first click went to the window underneath.
- **A notification on the screen comes back when a monitor goes off and on.** One case is left, in the known limits below.
- **Main and stack: a window you send away right after it opens stays where you sent it.** Sent to another monitor or workspace, hidden in the scratchpad or made floating just as the windows were being rearranged, it could come back. The others are still arranged, a stack in tabs stays in tabs, and it works with icons and signs in the workspace name too.
- **Main and stack: a key pressed while the windows are being rearranged no longer stops the arranging.**
- **Main and stack: the focus and the pointer stay where they should.** If the window in use leaves or closes during a rearrangement, the focus goes to the one used before it, even with a floating window around. The pointer doesn't move, even with `mouse_warping container`.
- **Main and stack: an app that enters fullscreen just as the windows are being rearranged stays in fullscreen**, and the other windows keep their widths. A split in the main area is also kept when a tab leaves the stack.

### Known limitations

- **On Debian 13, if all monitors are turned off or unplugged at the same time while a notification is on the screen, the first time after logging in it doesn't come back to the screen.** It stays in the notification center. A screen that only goes dark when idle isn't affected.
- **With one notification already on screen, the first click on another that arrives under a resting pointer can still go to the window underneath.** Moving the pointer a little first avoids it.
- **After a monitor goes off and on with a menu, popup or the window switcher open, sometimes no window has the keyboard.** Click a window to go on typing; if that isn't enough, switch to another workspace and back. This isn't new.
- **If a window closes by itself with the screen locked, just after the monitor in use goes off, the keyboard can be on the other monitor when you come back.** Only with main and stack. Click the window you were using. This isn't new.
- **Main and stack: in a workspace that Sway keeps in rows, closing the window in use can give the keyboard to a tiled window even if you were in a floating one before.** Click the floating window to go back to it. This isn't new.
- **Only Swaydesk's own windows, its launcher and its region selection close when the screen locks.** Menus of other programs, other launchers and a lock command of your own aren't covered.
- **The tray doesn't draw XPM, TIFF, TGA or PNM icons.**
- **With Light, a nearly white icon from a theme other than Papirus, or sent as an image file, can be hard to see in the bar or in a notification.**
- **With a light GTK theme whose background color can't be read from its files, the components stay dark in Light.**
- **On Ubuntu 26.04 and Debian 13, GDM can come back as the login screen.** If you replaced GDM with Swaydesk's login screen, an update of the `gdm3` package can put GDM back at the next restart. You can still log in: choose "Sway Desktop" in GDM's session list. The commands to get Swaydesk's login screen back, or to go back to GDM for good, are in the README, under "The Swaydesk login screen".

## 0.2.4 — 2026-12-26

A bar of our own at the top of the screen, in place of Waybar.

### Upgrading

- **From any 0.2 version:** `sudo apt upgrade` or `pacman -Syu`. From 0.2.2 or older, read the notes of the versions in between too.
- **Log out and back in after the upgrade.** The new bar starts at that login; until then the old one stays.
- **If you customized Waybar, those changes are lost in the Swaydesk session.** The new bar doesn't read Waybar's `config.jsonc` or `style.css`, and there is no option to go back to Waybar. Items turned off in Settings, under Desktop, or in the `[enabled.bar]` table of `config.toml` stay off.
- **Waybar stays installed, but isn't used.** Swaydesk doesn't need it any more, and it won't open as a second bar. If you use it elsewhere on Debian or Ubuntu, run `sudo apt-mark manual waybar`: otherwise `apt autoremove` may remove it, as nothing in Swaydesk asks for it any more. If you don't, you can remove it yourself: `sudo apt remove waybar` or `sudo pacman -Rs waybar`.

### Changed

- **The bar is now part of Swaydesk.** It has the same look, items and popups as before, and comes in the new `swaydesk-topbar` package, installed with `swaydesk-desktop`. Turning an item on or off and changing the accent color or the theme no longer restart it. If it ever crashes, it opens again by itself, and a notification tells you if that keeps happening.
- **Icons in the menus of the bar's tray.** The rows of an app's tray menu show the icons the app gives them.
- **Larger close, pin and delete buttons.** The close button of a notification, and the pin and delete buttons in the clipboard list, are easier to hit.
- **The install images no longer include Waybar.**

### Fixed

- **Swaydesk's menus and popups can no longer get what you type on the lock screen.** If the session menu, the app grid, the dock's menu, the clipboard list, the screenshot panel, the window switcher or a bar popup was open when the screen locked, it could receive what was typed there, your password included, and act on it. They now close when the screen locks, and don't open while it is locked. The launcher and an open region selection of a screenshot or recording close too. A restart or shutdown confirmation comes back after you unlock and counts again from the start.
- **A restart or shutdown confirmation left counting no longer acts right after waking from sleep.** It could happen on computers that sleep in "suspend to idle". The countdown starts again once the screen is on.
- **The launcher works over the dock's menu.** It now gets the keyboard, and Escape closes it. On Debian 13, the same goes for a bar popup, a tray menu and the app grid.
- **The bar comes back after a monitor goes off and on.** With Waybar, it sometimes stayed away until you logged in again.
- **A quick tap on Super opens the app grid after a shortcut too.** Right after a shortcut such as Super+2, the first quick tap on Super often did nothing.

### Known limitations

- **After a monitor goes off and on with a menu, popup or the window switcher open, sometimes no window has the keyboard.** Click a window to go on typing; if that isn't enough, switch to another workspace and back. This isn't new: 0.2.3 does it too.
- **The lock screen fix covers Swaydesk's own windows, its launcher and its region selection.** Menus of other programs, other launchers and a lock command of your own aren't covered.
- **The tray doesn't draw XPM, TIFF, TGA or PNM icons.**
- **With the main-and-stack arrangement, a window sent to another monitor right after it opens can come back to the monitor it left.** It's rare, no window is closed, and sending it again works. This isn't new: 0.2.3 does it too.
- **If a notification appears with the pointer already resting where its close button is, the first click doesn't close it and goes to the window underneath.** Moving the pointer a little before clicking avoids it. This isn't new: 0.2.3 does it too.
- **On Ubuntu 26.04 and Debian 13, GDM can come back as the login screen.** If you replaced GDM with Swaydesk's login screen, an update of the `gdm3` package, such as the one Ubuntu is offering now, puts GDM back at the next restart. You can still log in: choose "Sway Desktop" in GDM's session list. It isn't new in 0.2.4: 0.2.3 is affected too. To get Swaydesk's login screen back, run these three commands and restart; the last one keeps it there when `gdm3` is reinstalled or reconfigured:

  ```
  sudo systemctl disable gdm3
  sudo systemctl enable greetd
  echo /usr/sbin/greetd | sudo tee /etc/X11/default-display-manager
  ```

  To go back to GDM later on Ubuntu (not on Debian 13, see below), run these and restart:

  ```
  sudo systemctl disable greetd
  echo /usr/sbin/gdm3 | sudo tee /etc/X11/default-display-manager
  sudo systemctl enable gdm3
  ```

  On Debian 13 these commands don't work, because `systemctl enable gdm3` does nothing there: use the commands for Debian in the README, under "The Swaydesk login screen".

## 0.2.3 — 2026-12-25

Workspaces of their own on each monitor, monitors on a second graphics card, a main window with a stack beside it, and components that take the background of your dark theme.

### Upgrading

- **From any 0.2 version:** `sudo apt upgrade` or `pacman -Syu`. From 0.2.1 or older, read the notes of the versions in between too.
- **Log out and back in after the upgrade.** With two or more monitors, that login is also when each one gets its own workspaces.

### Added

- **Each monitor has its own workspaces.** With two or more monitors, Super+1 to Super+9 and the bar stay on the monitor in use. When one is unplugged, its windows join the workspaces of the one that stays, and go back when it returns. If the keyboard was on that monitor, it goes back too, unless you changed window or workspace in the meantime, or are using the other monitor at that moment (on Debian 13, it can also go back while you type there without a pause). It starts at the next login; with one monitor nothing changes. Turn it off with "Separate workspaces on each monitor" in Settings, under Desktop, or with `workspaces_per_monitor = false` in the `[enabled]` table of `config.toml` and `swaymsg reload`. "Main monitor" in Displays, or `primary_monitor`, chooses the first monitor: it is saved when you click Apply (or Keep, if the layout changed too) and also applies from the next login. A main monitor that lights up after the session started counts only from the login after that. If you have a shortcut or script of your own with `workspace number 3`, it goes to the first monitor: use `swaydesk-workspaces go 3` for the one in use. The whole feature stays off if your own Sway config already assigns workspaces to outputs. It comes in the new `swaydesk-workspaces` package, installed with `swaydesk-desktop`.
- **A monitor on the second graphics card.** On a computer with two graphics cards, such as an Intel and NVIDIA laptop, the session can now also open the other card when it has an external output, so a monitor connected to that port can show up. It is off by default: put `external_gpu = true` under `[enabled]` in `~/.config/swaydesk/config.toml` and log in again. The card of the internal screen still draws the desktop. The other card may stay awake and use more battery, even without a monitor. If the other card cannot show the desktop, for example with a broken driver, its monitor stays off, the main screen keeps working and a notification says so.
- **Main and stack.** With `auto_tiling = "main-stack"` (`swaydesk-desktop-config set auto_tiling main-stack`, then `swaymsg reload`), the newest window takes a main area on the left and the others are stacked on the right; the move keys and mouse drags reorder them. It honors `auto_tiling_workspaces`. It comes in the new `swaydesk-main-stack` package, installed with `swaydesk-desktop`.
- **Automatic tiling only where you want it.** The new `auto_tiling_workspaces` key lists the workspaces automatic tiling applies to (`swaydesk-desktop-config set auto_tiling_workspaces 1,3`, then `swaymsg reload`; `all` goes back to every workspace).

### Changed

- **The components take the GTK theme's background.** With a dark theme, the bar, dock, app grid, popups, notifications and lock screen use the theme's window color instead of a fixed gray; applying another theme in Swaydesk changes them without logging out. They keep the gray with a light theme, with one whose background is too light for white text, or when the theme's color can't be read from its files (Adwaita-dark, for one). The login screen doesn't change. If you changed the bar's background in Waybar's style.css, add "name": "no-opacity" to the bar in Waybar's config to keep yours.
- **Screen recordings have a constant 30 frames per second.** Before, frames were recorded only when the screen changed, and some players and editors handle such a file badly.

### Fixed

- **A restart or power-off confirmation can no longer act after being replaced.** Now and then, when a session menu, a confirmation or the screenshot and recording panel opened over another, the new one was left with no way to close it by opening it again, and a confirmation left like this still acted when its countdown ended. Now it is closed properly, a confirmation only acts while it is the current one, and a notification tells you when an action was not done.
- **Menus and confirmations no longer act unseen.** On Sway 1.10 (Debian 13), the session menu, a bar popup, the screenshot panel or the app grid could stay invisible, holding the keyboard, after their monitor was turned off and on; they now close. A restart or shutdown confirmation only counts down while the screen is lit and unlocked, and a key pressed to wake the screen does not log out, suspend, restart or shut down. If the confirmation's monitor goes away it may be cancelled; ask again. The app grid gets the fix at the next login.
- **Logging out no longer reports that it failed.** Sway closed before answering the request, so a logout that worked left a "Could not run: Log out" notification for the next session. Now that error is not reported when Sway leaves within 10 seconds.
- **The login screen uses the main graphics card only.** With two cards, one of them without 3D, it could stay black. A monitor connected only to the second card shows no login screen.
- **Installing on Linux Mint 27.** Installing `swaydesk-desktop` no longer stops with a file conflict between `bibata-cursor-theme` and Mint's own `mint-cursor-themes`: the cursors that Mint already has are used.
- **The browser's "is sharing your screen" window is hidden again.** With Chromium 156 it stayed on screen; it goes to the scratchpad as before, including when audio is shared or the browser is in Spanish. Takes effect after you log in again.
- **Screen recording uses the graphics card.** It was encoded by the processor even where the card can encode H.264. If the card's encoder fails to start, the recording goes on with the processor.
- **Stopping a recording right away no longer says it was saved.** It left a video with nothing in it; now the file is removed and the notification says the recording was too short.
- **`Include` and `Set` with a capital letter in your Sway files are read too.** Shortcuts in such files were missing from the shortcuts window, and border colors in them were painted over by a new accent color until the next reload.

### Known limitations

- **The bar may not come back after a monitor goes off and on.** Logging out and back in brings it back, and so does restarting only the bar, in a terminal: `/usr/libexec/swaydesk/sway-waybar restart` (on Arch, `/usr/lib/swaydesk/sway-waybar restart`). On Debian 13 it often comes back by itself after about a minute. This isn't new: 0.2.2 does it too.
- **After a monitor goes off and on with a menu, popup or the window switcher open, sometimes no window has the keyboard.** Click a window to go on typing; if that isn't enough, switch to another workspace and back. This isn't new: 0.2.2 does it too.

## 0.2.2 — 2026-12-23

Windows that arrange themselves in a spiral, a new app for Sway's own settings, a change of accent color without the flicker, and a notification center that stays quick with a long history.

### Upgrading

- **From any 0.2 version:** `sudo apt upgrade` or `pacman -Syu`. From 0.2.0.2 or older, read the 0.2.1 notes below too.
- **Log out and back in after the upgrade.** The dock, the app grid, the volume indicator and the window switcher that are already running are still the old ones, and follow a new accent only after that login.

### Added

- **Automatic tiling: the spiral.** With `auto_tiling = "spiral"` in `~/.config/swaydesk/config.toml`, each new window splits the focused one along its longer side. It is off by default; `swaymsg reload` applies the change. It uses your distribution's `autotiling` package: recommended on Debian and Ubuntu, optional on Arch (`sudo pacman -S autotiling`), and already on the ISOs. A split you chose by hand may be undone when the next window opens.
- **Sway Tweaks, a new app for Sway's own settings:** borders, gaps, focus and mouse, workspaces and layout. It is a separate package, `sway-tweaks`, that works on any Sway desktop; the new ISOs bring it, and elsewhere you install it from the same repository. With it installed, Settings gets a "Sway" entry that opens it.
- **Image and video thumbnails in Thunar.** On Debian and Ubuntu, `swaydesk-desktop` now recommends `tumbler` and `tumbler-plugins-extra`. On Arch they are optional: `sudo pacman -S tumbler ffmpegthumbnailer`. The new ISOs bring them.

### Changed

- **The notification center shows the 5 newest notifications of each app,** with a "Show N more" link for the rest. The history still keeps up to 200.

### Fixed

- **The screen no longer flickers when the accent color changes,** in the Theme app or at the first login of the day, when the accent follows the new Bing wallpaper. Sway, the bar, the dock, the app grid, the volume indicator and the window switcher now take the new color in place, with no restart. Border colors you set yourself (`client.*` lines in `99-local.conf` or in Sway Tweaks) still win. Sway reloads only when such lines can't be applied again safely, for example with a `;` in them.
- **The screen no longer goes black for a moment when the wallpaper of the day changes.**
- **The notification center no longer stalls with a long history.** It updates only the notifications that changed; with 200 notifications with large images, it opened in about 0.3 s instead of 1.4 s in our test.
- **Displays: the rescue for when every screen is off now also works on a screen whose preferred mode is refused.** It tries smaller modes one by one, and 1280x800 last.
- **Clipboard: when the clipboard tools fail to store something you copied, the log now says why.** Content over 5 MB is still left out of the history without a message.

## 0.2.1 — 2026-12-07

A release of choices: the theme gets square corners and one opacity for the components, Displays gets VRR and tearing per monitor, your own Sway file now wins over Settings, other apps can follow the theme, and the launcher gets session actions and a dimmed backdrop.

### Upgrading

- **From 0.2.0, 0.2.0.1 or 0.2.0.2:** `sudo apt upgrade` or `pacman -Syu`. From an older version, read the 0.2.0 notes below.
- **Your Sway file is now `99-local.conf`, read last.** At the first login `50-local.conf` is renamed with its content intact, and a notification tells you once which lines now win. An old output, keyboard or mouse line in it now wins over what you chose in Settings or Displays, so a monitor mode or the keyboard can change at that login. A file of yours numbered between the two (for example `70-mine.conf`) no longer wins over it.
- **kitty and herdr followed the theme on their own up to 0.2.0.2; now they only do with their switch on** (Theme app, or `swaydesk-theme apps kitty on` / `swaydesk-theme apps herdr on`).
- **The login screen now always uses its own accent** (the default, or the one in `/etc/swaydesk-greeter/config.toml`), not each account's. The change shows at the next start of the login screen; a value stored before stays unread in the account's AccountsService file.

### Security

- **The login screen no longer reads a per-user accent,** and no maintainer script restarts accounts-daemon any more: less surface at the one screen that runs before login.

### Added

- **Session actions in the launcher.** Type Lock, Log out, Suspend, Restart or Shut down in the launcher or in the app grid's search. Log out, restart and shut down ask first and wait for your click.
- **The launcher dims the screen behind it** (the bar and the dock too), as the app grid does, and a click outside closes it. On SwayFX the dim has no blur.
- **Displays: VRR and tearing per monitor.** Each screen has an Adaptive sync (VRR) switch and a Tearing switch, both off by default.
- **Other apps can follow the theme,** one switch per installed app in the Theme app or with `swaydesk-theme apps <app> on|off`: kitty, herdr, Alacritty, Ghostty, WezTerm, foot and btop. All start off. They get a 16-color terminal palette made from the style and the accent, and switching one off removes only what the theme added. For WezTerm, Swaydesk writes the color scheme and shows the line to add to your configuration. After a foot upgrade, until the next login (or Apply), new foot windows may show a configuration error.
- **Theme: square corners and one opacity for the components.** A new Components section in the Theme app (and in Settings → Appearance) has a Square corners switch and a Same opacity for all the components switch with a slider from 80 to 100 %. They write the `corners` and `component_opacity` keys, which you can also set by hand. The launcher follows the corners; its colors stay outside the opacity. Colored text and icons lighten only to 3:1 contrast, so the color keeps its meaning.
- **A "Sway" shortcut profile,** with the keys of Sway's default config (H/J/K/L and the arrows, Super+Shift+number without following, the resize mode, the scratchpad). It has 9 workspaces, so Sway's workspace 10 (Super+0) is left out.
- **The Pause and Stop media keys,** as in the stock Sway config, also while locked.
- **Audio popup: a warning when a card's profile turns its microphone off,** with a Turn on button. Nothing switches by itself.
- **Accessibility names:** popups, menus, switches, sliders and login fields have names for screen readers. The lock screen and the iwd password window still run without accessibility, and so does the login screen.
- **CachyOS is listed as a tested distribution.** It comes with jack2, so leave `pipewire-jack` out of the Arch install command there.

### Changed

- **Your Sway file is 99-local.conf, read last,** so it wins over Settings (Keyboard, Mouse and touchpad) and Displays; the panels show which of its lines win. Displays applies your output lines again after every profile check, so they also win on reload and when a monitor is plugged in. The system keyboard has its own file, `10-system-keyboard.conf`, written again at each login (an untouched keyboard block leaves your file; an edited one stays).
- **Settings → Desktop: the Dock, App grid, window switcher and OSD switches act at once,** without waiting for the next login.
- **Settings lists only the installed shortcut profiles.** The profile in use stays selected, with a note naming the package that brings it if its file is missing.
- **Input method: the fcitx5 tray icon is hidden** (Sway switches the layout, and the icon didn't list the Settings center's layouts); its settings stay in the app grid, and the Arch ISO now ships `fcitx5-configtool`.
- **The Screenshot and Record Screen entries no longer name a shortcut,** which differs between profiles.
- **The network popup keeps accessibility when NetworkManager is running;** it turns it off only to act as the iwd password agent.
- **Configuration warnings start with the program's name and end with the file** (`<program>: config: … (<file>)`), are printed once per process, and the query calls the session scripts make at login (`get`, `enabled`, `waybar`) no longer print them.

### Fixed

- **Lock screen with two screens: one password for all.** What you type shows on every screen and any screen's button submits it; before, the keyboard stayed on the first screen.
- **A screen plugged in or turned back on while locked gets its background** on the Python lock (Debian 13, Ubuntu); it stayed grey.
- **The notification server refuses an unknown argument** instead of starting a second daemon that waited for the bus name forever.

## 0.2.0.2 — 2026-12-05

Fixes on top of 0.2.0.1 for machines that also have KDE or JACK: the KDE wallet opens with the login password, KDE no longer shows a second Bluetooth icon, and on Arch an installed jack2 stays.

### Upgrading

- **From 0.2.0 or 0.2.0.1:** `sudo apt upgrade` or `pacman -Syu`. From an older version, read the 0.2.0 notes below.

### Changed

- **On Arch, the install command now also names `pipewire-pulse`,** which recording with sound needs.

### Fixed

- **The KDE wallet opens with the login password in the Swaydesk session,** without asking again, as in Plasma (with kwallet-pam installed).
- **KDE no longer shows a second Bluetooth icon:** blueman's applet is skipped there when KDE's own Bluetooth (bluedevil) is installed. To keep blueman in KDE, copy `/etc/xdg/autostart/blueman.desktop` to `~/.config/autostart/`. GNOME is unchanged.
- **On Arch, an installed jack2 stays with Swaydesk:** `swaydesk-desktop` now depends on any JACK provider instead of `pipewire-jack`, and on `pipewire-audio`. New installs from the ISO or the install command still get `pipewire-jack`.

## 0.2.0.1 — 2026-12-04

Fixes on top of 0.2.0: the password fields of the lock screen and the network popup, the screen that stayed black after idle on Arch, the lock screen by mouse, touch and virtual keyboard, and an icon of its own for Displays.

### Upgrading

- **From 0.2.0:** `sudo apt upgrade` or `pacman -Syu`. From an older version, read the 0.2.0 notes below.

### Security

- **The lock screen and the network popup start without the accessibility bus,** so their password fields stay off it. For now, a screen reader doesn't work in these windows.

### Added

- **Lock screen: an "Unlock" button** for mouse and touch.

### Changed

- **Displays has its own icon,** a monitor with a lit screen, easier to see in the dock and the app grid.

### Fixed

- **The screen comes back on after it turns off from idle** on Arch with Sway 1.12: the first "power on" could be lost, so Swaydesk now checks the screens and sends it again, also with the session locked (tested in virtual machines, not on real hardware).
- **On Debian 13, the Enter of a virtual keyboard now submits the password** on the lock screen (tested with wtype).

## 0.2.0 — 2026-11-28

Swaydesk now has a Settings center: one window, with a panel for each part of the desktop, from the keyboard and the mouse to the idle times, the default apps and the language. Desktop Theme and Displays become two of its panels, and they stay separate apps as well.

### Upgrading

- **From 0.1.8, 0.1.9 or 0.1.10: `sudo apt upgrade`**, the Software app or `pacman -Syu`. Plain `apt-get upgrade` lists the Swaydesk packages as not upgraded, because the full desktop now brings a new package, `swaydesk-settings`.
- **From 0.1.6 or 0.1.7:** on Debian and Ubuntu, upgrade with `sudo apt full-upgrade`, and read the 0.1.10, 0.1.8 and 0.1.7 notes below. On Arch, `pacman -Syu` asks "Replace swaydesk-scripts with swaydesk-common?": answer yes.
- **The full desktop gets the Settings center by itself.** `swaydesk-desktop` and the `swaydesk-apps` group now bring `swaydesk-settings`. With only some components installed, add it with `sudo apt install swaydesk-settings` or `sudo pacman -S swaydesk-settings`.

### Added

- **The Settings center** (`swaydesk-settings`, **Settings** in the app grid). It's one window, with the panels in a sidebar.
  - **Appearance:** the Desktop Theme page: accent colour, light or dark, icons and cursor size.
  - **Displays:** the Displays page, with the map, Apply with the 15-second undo, and the profiles.
  - **Keyboard:** the layouts and their order, the key that switches between them, the key repeat delay and rate, and Num Lock at login. The first row is the system keyboard, and adding a layout keeps it. **Use the system keyboard** goes back to it, and the login screen always uses it.
  - **Mouse and touchpad:** the speed, natural scrolling and the left-handed button; with a touchpad, also tap to click and disable while typing.
  - **Power and lock:** when to lock, turn the screen off and suspend (on battery), from Never to 60 minutes, applied at once. With power-profiles-daemon running, also the power profile.
  - **Desktop:** turn the session's components and the bar's modules on and off, and pick the shortcut profile. It shows what the system's `/etc/swaydesk/config.toml` sets and which components aren't installed, and says when each change applies.
  - **Default apps:** the web browser, mail, text editor, images, PDF, video and music apps, plus the file manager and the terminal.
  - **Region:** the language (at the next login), the weather city and the holidays country.
  - **About:** the system and its hardware, with **Copy info** for a bug report. The copied text is in English and leaves out the device name; `swaydesk-settings --about` prints the same report.
  - **Network, Bluetooth and Sound** show up when their program is installed (`nm-connection-editor`, `blueman-manager`, `pavucontrol`), and open it. `swaydesk-settings --panel network` without the program names the package to install for your distribution (`network-manager-gnome` on Debian and Ubuntu, for instance).
- **Where it shows up:** with the Settings center installed, **Settings** appears at the right end of the System popup's footer and as the first card of the Help app's "Using Swaydesk" tab. Each panel also has its own menu entry (Keyboard, Mouse and touchpad, Power and lock, Desktop, Default apps, Region, About), kept out of the app grid's pages and found by its search. In a Sway session, the Desktop Theme and Displays icons open their panel in the Settings center; without it, they open their own windows, as before.
- **Open a panel directly:** `swaydesk-settings --panel keyboard`, say, or from the entry's actions in the menu. Other names work too (`theme`, `screens`, `touchpad`). With the window already open, the panel shows there. `man swaydesk-settings` lists every panel and what it writes.
- **Desktop Theme and Displays stay separate apps**, with their own windows and packages. The Settings center doesn't need them: their panels appear when they're installed. Each app still works without the Settings center.
- **The Keyboard and Mouse and touchpad panels apply each change at once**, and write only the keys you changed, to `~/.config/sway/config.d/80-input.conf`. Changing the repeat rate doesn't reset the active layout. Num Lock applies at the next login. A setting for a single device in your own Sway config still wins for that device, and the panel names it. On plain Sway, if your config doesn't read that folder, the panel shows the `include` line to add.
- **SwayFX effects in Appearance.** On SwayFX, the Appearance page (in Desktop Theme and in the Settings center) has an effects section: rounded corners, blur, shadows, layer blur, the dimming of inactive windows and, on SwayFX 0.6 or later, the animations. They come from `[effects]` in `config.toml` and apply as you change them, without Apply. `sway-theme effects` lists and changes them from the command line. On plain Sway the section doesn't show.
- **The Settings center in the dock.** The dock of a new user now pins the Settings center after the terminal; existing docks keep their pins (pin it from the dock menu, or `swaydesk-dock pin org.swaydesktop.Settings`). On the live ISO, the dock also pins Desktop Theme, Displays, Help, Screenshot and Record Screen, before the installer.
- **Pick your terminal.** The new `terminal` key in `config.toml`, also set in **Default apps**, is what Ctrl+Alt+T, the Yazi key and the terminal apps opened from the app grid use. Empty, it's kitty, as before. Without kitty, the first installed of foot, alacritty, ptyxis, kgx, konsole and xfce4-terminal is used. A terminal set but not installed opens kitty and logs a warning. With none of these, the system's own terminal opens (`xdg-terminal-exec` or `x-terminal-emulator`).
- **Your files keep their comments.** The Settings center writes only the keys you change in `~/.config/swaydesk/config.toml` and `~/.config/mimeapps.list`. A value the config would refuse is never written. An empty field removes the key, so the default applies again.

### Changed

- **`swaydesk-apps` now also brings the Settings center**, and so does `swaydesk-desktop`.
- **`swaydesk-settings` installs on its own.** On Debian and Ubuntu it recommends `swaydesk-theme-tool`, `swaydesk-displays` and `swaydesk-caffeine` (for the Appearance, Displays and Power and lock panels) and `pci.ids` (the graphics card names in About), and suggests the network, Bluetooth and sound tools and power-profiles-daemon. On Arch, each of these is an optional dependency named after its panel.
- **Default apps shows app names in the config's language.** When that differs from the session's, an app translated only by the distribution's language packs (on Ubuntu) shows its untranslated name.
- **Appearance says when nothing was applied yet.** On a plain Sway where no theme was ever applied, the page (in Desktop Theme and in the Settings center) described the defaults as the current look. It now says "Nothing applied yet: the desktop keeps its current look until you press Apply".

### Fixed

- **Apply in Desktop Theme without `gsettings-desktop-schemas`.** Without that recommended package, Apply showed "Could not update: theme in dconf (gsettings)", although nothing reads those keys then. It now skips that step and applies the rest. With the schemas, a real failure still shows, now with its cause. With no icon theme, the summary reads "(none)" instead of "?".
- **The Settings center runs from the path where it was found.** The System popup's link and the Desktop Theme and Displays entries ran `swaydesk-settings` by name, so a relative folder such as `.` early in your `PATH` could run another program of that name from the current folder. They now run the file in the system folder (`/usr/bin/swaydesk-settings`) that the check found.
- **Screen readers name more controls:** Desktop Theme's Light and Dark buttons, the icon-only buttons (Desktop Theme's revert, Settings' Use the default and the Keyboard layout buttons), the switches and number fields of Settings and Displays, and the Python Desktop Theme's wallpaper-colour switch and info-bar close button.

### Known limitations

- On Ubuntu, changing the theme may show a system notification that offers to install the themes for snap apps. The password is asked for only if you accept or click the notification, and the theme applies to everything else without it.
- **On Arch with Sway 1.12, the screen may stay black after it turns off from idle**, because the first "power on" doesn't take (seen in a QEMU VM; not confirmed on real hardware). Run `swaymsg "output * power on"` from a terminal or over SSH to bring it back. Fixed in 0.2.0.1.

## 0.1.10 — 2026-11-27

A cursor theme of your choice, with Bibata as the default cursor on Debian and Ubuntu, and a round of fixes: one screenshot at a time, third-party GTK 4 apps dark on Debian 13, the network popup on a PC without Wi-Fi, and switches that keep a Mint-Y theme's look. The empty transitional `swaydesk-scripts` leaves, and the site moves to https://swaydesk.org.

### Upgrading

- **From 0.1.8 or 0.1.9:** `sudo apt upgrade` or `pacman -Syu`. Plain `apt-get upgrade` lists the Swaydesk packages as not upgraded, because 0.1.10 brings a new package, `bibata-cursor-theme`. On Arch, `pacman -Syu` asks "Replace swaydesk-scripts with swaydesk-common?": answer yes. On Debian and Ubuntu, `swaydesk-scripts` stays installed, empty, and you can remove it with `sudo apt remove swaydesk-scripts`.
- **From 0.1.6 or 0.1.7:** on Debian and Ubuntu, upgrade with `sudo apt full-upgrade`. `apt upgrade` lists every Swaydesk package under "Not upgrading" and exits without an error, because `swaydesk-scripts` has to be removed. Then read the 0.1.8 and 0.1.7 notes below.

### Changed

- **A cursor theme of your choice.** A new `cursor_theme` key at the top level of `config.toml` picks any installed cursor theme (a folder with `cursors/`). `swaydesk-desktop-config apply` and the Theme app apply it at once: Sway's cursor, the GTK settings, `gsettings` and the session's `XCURSOR_THEME`. Without the key, the automatic cursor stays: Bibata Modern Classic on Debian and Ubuntu, Capitaine on Arch. A theme that isn't installed only warns. Removing the key brings back the automatic cursor, unless you set the cursor some other way. A `seat … xcursor_theme` line of your own in `~/.config/sway/config.d` still wins, and apply says so.
- **Bibata on Debian and Ubuntu.** `swaydesk-desktop` now recommends `bibata-cursor-theme`, which is in the Debian 13, Debian testing and Ubuntu 26.04 archives. Fresh installs and upgrades get the session's Bibata cursor instead of Xcursor's default.
- **`swaydesk-scripts` is gone.** The empty transitional package from 0.1.7 left in 0.1.10, earlier than the 0.2.0 the 0.1.8 notes announced. `swaydesk-common` takes it over: on Arch, `pacman -Syu` replaces it; on Debian and Ubuntu it is removed when coming from 0.1.6 or 0.1.7 and stays as an empty package from 0.1.8 or 0.1.9.
- **The site is now https://swaydesk.org;** the old address redirects. The packages' homepage, the snippets' links and the installer's branding point there.

### Fixed

- **One screenshot or recording at a time.** A second Print while you are still selecting an area does nothing, instead of starting another selection. The recording key during a recording only shows a notice. A screenshot during a recording still works.
- **GTK 4 apps are dark with adw-gtk3-dark on Debian 13.** Volume Control (pavucontrol) and the other GTK 4 apps that don't use libadwaita opened light under the dark style, with GTK older than 4.20. This is fixed in `adw-gtk-theme` 6.5-2, in the Debian and Ubuntu repositories; Ubuntu 26.04 and Arch were already dark.
- **The network popup on a PC without a Wi-Fi card** shows Wi-Fi as unavailable ("No Wi-Fi adapter") instead of a switch that did nothing. A card plugged in later works without reopening the popup.
- **Switches keep a Mint-Y theme's look.** With a Mint-Y theme (such as Mint-Y-Dark-Orange), a switch that was on, like the Theme app's "Use the wallpaper's color" or Displays' "On", showed a square accent-colored box around Mint-Y's own pill. It now keeps the pill. Other themes keep the accent-colored switch, and the selected radio button is round in every theme.
- **`swaydesk-desktop-config apply` only suggests restarting the components you have installed.** On a plain Sway with just one Swaydesk app, it no longer mentions the app grid, the dock, Waybar and others you don't have.
- **Ubuntu's update notifier shows its icon in the tray.** It was a blank spot in the bar with Papirus; `swaydesk-common` ships the missing `system-software-update-symbolic` icon as a fallback.
- **Config warnings are printed once.** An invalid key in `config.toml` (for example a bad `cursor_theme`) was printed twice by `swaydesk-desktop-config apply`, and the dock, the bar's popups and the other components repeated it in the session log each time they read the config (the dock on every reload). Each warning now appears once per program run; a new or different one still shows.

## 0.1.9 — 2026-11-26

The accent color reaches the stock widgets of every Swaydesk app, Sway's tabs and the login screen follow it too, and a round of fixes: the weather follows a new city right away, Displays undoes a layout you never confirmed even if the app never starts again, and the files Swaydesk generates carry an English header.

### Upgrading

- **From 0.1.8: nothing to do.** `apt upgrade`, the Software app or `pacman -Syu`.
- **From 0.1.6 or 0.1.7:** read the 0.1.8 and 0.1.7 notes below.

### Changed

- **The accent color is on every Swaydesk app's own widgets.** Switches, suggested buttons, checks, sliders, selected rows and focus rings in Displays, the dock, the notifications, the lock screen and the other Swaydesk apps used to stay GTK's blue whatever the accent was; they now take the accent from the Theme app. A `~/.config/gtk-4.0/gtk.css` of your own still wins.
- **The Theme app shows the style in use in the accent color.** The Dark or Light toggle that is selected is painted in the accent, in any theme.
- **Sway's tabs look like tabs.** The titlebars of tabbed and stacked groups are taller, with the title centred, in semibold and a thin outline around each. They come in three levels from the accent: the focused tab in the accent, the visible tab of an unfocused group in a darker one (a lighter one with a light theme), and the others in grey with dimmed text. Window borders don't change. On plain Sway, `swaydesk-theme-tool` ships the same look as the opt-in `50-swaydesk-theme-tool.conf`.
- **The login screen takes each user's accent.** Once an account is selected, `swaydesk-greeter` shows the color that user picked in the Theme app, read from AccountsService: `swaydesk-common` installs a small extension interface, and `swaydesk-desktop-config` stores the color there whenever it changes and at each login. Each user can change only their own. Without `accountsservice`, or for "Other user…", the screen keeps the color in `/etc/swaydesk-greeter/config.toml`. Installing `swaydesk-common` restarts `accounts-daemon`, which reads new interfaces only when it starts; the login screen's user list stays.
- **The files Swaydesk generates have an English header:** a `Generated by sway-desktop-config: …` line instead of the Portuguese one, in the GTK `settings.ini`, qt5ct/qt6ct, the Sway `config.d` snippets, `sway-mimeapps.list`, the Waybar config and the accent color's `gtk.css`. The old header is still recognised, so files from earlier versions are rewritten with the new one, and a file without either header is still left alone. After a downgrade to 0.1.8 or older, those versions treat the English files as your own and stop updating them.

### Fixed

- **The weather follows a new city right away.** After `weather_location` changed in `config.toml`, the bar icon and the popup kept showing the old place for up to 15 minutes. Without a network, the placeholder now shows instead of the old city.
- **Displays undoes a layout you never confirmed, even if the app doesn't start again.** In 0.1.8, a layout left unconfirmed when the app was killed or the session ended was undone only at the app's next start. The profile service now undoes it at login, when screens are connected or removed, on a Sway reload and before it applies a profile.
- **The Arch update notice forgets updates already installed.** After updating and rebooting, the bar showed the updates you had just installed until the next check. At login, the cached list is now checked against the installed versions, without the network, and the first check runs 30 s after login instead of 5 minutes.
- **Applying a theme no longer reports herdr as failed when herdr isn't running.** The new accent is written, and herdr reads it at its next start; a running herdr is still reloaded, and a reload that fails (for example, with a broken herdr config) is now reported, although herdr exits successfully.
- **Displays and Help are dark with adw-gtk3-dark on Debian 13,** and the Swaydesk windows follow a theme change while they are open: Displays, Help and the Theme app's own window used to keep the theme they started with.
- **Light text on the dark popups with adw-gtk3-dark on Debian 13.** The notification cards, the calendar and the other always-dark surfaces (the bar popups, the dock, the notices, the app grid, the OSD, Alt+Tab) showed some text and icons in black on the dark background.
- **The restart hints after `swaydesk-desktop-config apply` work in a package install.** They named the dotfiles' scripts (`~/.local/bin/…`), which a package install doesn't have. In the Swaydesk session they now give `sway-waybar restart` and a command the session answers by reopening the app grid and the OSD; on plain Sway, the units of the opt-in snippets.
- **No Waybar warning on plain Sway without Waybar.** `swaydesk-desktop-config generate`, which the Theme app runs, printed `waybar config not generated: … No such file or directory` when there was no Waybar config at all. It now skips the bar quietly, and still warns when a Waybar config exists but can't be used.
- **`swaydesk-common` depends on `hicolor-icon-theme`.** It installs the desktop's icons in `/usr/share/icons/hicolor`, and without that theme's index GTK doesn't look there: on a minimal system, the icons were missing. On Arch, each package also depends on the libraries it links, such as `glibc` and `libgcc`.

## 0.1.8 — 2026-11-26

A click on a screenshot or recording notice opens the file, and the install images open pictures in Loupe and PDFs in Papers. Apps opened from the dock and the app grid now run in their own systemd scope, every Swaydesk program answers `--help` and `--version`, and search fields come in three sizes.

### Upgrading

- **From 0.1.7: nothing to do.** `apt upgrade`, the Software app or `pacman -Syu`.
- **From 0.1.6:** read the 0.1.7 notes below first. On Debian and Ubuntu, upgrade with `apt upgrade` or `apt full-upgrade`, not `apt-get upgrade`; on Arch, with a full `pacman -Syu`.
- **`swaydesk-scripts` no longer holds anything back.** This empty transitional package now depends on any version of `swaydesk-common`, so when it leaves the repository in 0.2.0, a copy left installed won't keep the other packages at 0.1.8. You can still remove it at any time; removing it doesn't uninstall anything.

### Added

- **A click on the screenshot or recording notice opens the file** in its default app, from the toast or later from the notification center. The notices now come from "Swaydesk" instead of "notify-send". For this, on Debian and Ubuntu `swaydesk-capture` recommends `xdg-utils` and `libglib2.0-bin` (gdbus); on Arch, `xdg-utils` is an optional dependency.
- **Install images: Loupe and Papers** are the default image and PDF viewers on a new install from the Debian 13 and Arch images. The packages don't change, and an app you choose with "Open with" or `xdg-mime default` still wins.
- **Each app opened from the dock or the app grid gets its own systemd scope** (`app-swaydesk-….scope` in `app.slice`), as on GNOME and KDE. Restarting the dock or the grid no longer lists their apps as left-over processes, and the apps stay open.
- **`--help` and `--version` on every Swaydesk program**, without a display: `--version` prints the program and the package version, and `--help` the usage. Before, none had `--version`, and most opened a window or waited for the screen.
- **The accent-color portal on plain Sway.** `swaydesk-portal` ships an opt-in `sway-portals.conf` in `/usr/share/swaydesk/xdg-desktop-portal/`: copy it to `~/.config/xdg-desktop-portal/` (it says what it needs) and apps that ask the portal for the accent color get Swaydesk's. Screen sharing, screenshots and idle inhibit keep working as with Sway's own file. Nothing turns on by itself; inside the Swaydesk session, nothing changes.

### Changed

- **Search fields come in three sizes:** large in the app grid, regular in the Desktop Theme app and Help, and compact in the clipboard popup. 0.1.7 gave them all the launcher's size, too big outside it.
- **The system keyboard block** in `~/.config/sway/config.d/50-local.conf` has a header in your session's language that says what it does: it follows the system keyboard at every login until you edit it. An existing block takes the new header at the next login.
- **Package descriptions and man pages** now say what the packages do: `swaydesk-portal` gives only the accent color, `swaydesk-network` asks for the Wi-Fi password itself only with iwd, `swaydesk-keyring` acts only where gnome-keyring needs it (Debian 13), and `swaydesk-desktop-config(1)` documents the `keys` command.

### Fixed

- **A `true` for a bar module** in your own `config.toml` (`[enabled.bar] weather = true`) now beats a `false` in the system's `/etc/swaydesk/config.toml`. The module stayed hidden.
- **Help shows "Show this help" once**, with both Super+F1 and Super+/. It was two rows.
- **Displays undoes a layout you never confirmed** when the app goes away while it asks "Keep these display settings?": closed, stopped, or killed (then at its next start). The unconfirmed layout, possibly a blank screen or the wrong scale, stayed on screen.

## 0.1.7 — 2026-11-24

Every Swaydesk component is now its own package, so you can install just the ones you want on plain Sway, and start them with a user service or a Sway snippet. Also: one search field across the desktop, modelled on the launcher's, and on Arch, ç on AltGr+, at the console. Desktop Theme also sets the cursor size, and `swaydesk-lock` locks the screen on its own.

### Upgrading from 0.1.6

- **Debian and Ubuntu: upgrade with `apt upgrade`, `apt full-upgrade` or the Software app.** This release adds new packages, and `apt-get upgrade` never installs new packages, so it would keep the Swaydesk packages at 0.1.6.
- **Debian and Ubuntu: upgrade from the repository, not with a few 0.1.7 `.deb` files.** Installing only some of the new packages over 0.1.6 (for example `swaydesk-common` and `swaydesk-caffeine` from local files) makes apt remove the 0.1.6 `swaydesk-widgets` and `swaydesk-scripts`, whose files the new packages take; it lists them under "REMOVED" before asking. Upgrading every package from the repository removes nothing.
- **Nothing to do for a full install.** `swaydesk-desktop` brings every component, as before. `swaydesk-widgets`, `swaydesk-theme` and `swaydesk-session` become empty metapackages that bring the same components, so an upgrade keeps everything.
- **If you call `sway-lock`, `sway-shot` or `sway-rec` from your own Sway config**, and you don't have the full desktop, install `swaydesk-lock` or `swaydesk-capture`; for `sway-osd` (the volume and brightness keys), `swaydesk-osd`. Each helper script, and each bar icon, now ships with the component that uses it. An upgrade of a system that had only one component (the app grid, say) keeps that component's scripts and drops the ones it never used.
- **`swaydesk-scripts` is now transitional and empty, and goes away in 0.2.0.** You can remove it now. Removing it doesn't uninstall anything. If you installed it on its own, install the components whose scripts you use: `swaydesk-lock`, `swaydesk-capture`, `swaydesk-drawer`, `swaydesk-caffeine` or `swaydesk-osd`.
- **`swaydesk-lock` on its own doesn't lock the screen when idle.** On plain Sway (or any other session), bind it to a key and let your own swayidle call it, for example:
  `bindsym Ctrl+Alt+l exec swaydesk-lock`
  `exec swayidle -w timeout 600 swaydesk-lock before-sleep swaydesk-lock`
  Or include the lock's snippet, which has both lines: `include /usr/share/swaydesk/sway/config.d/50-swaydesk-lock.conf`. Inside the Swaydesk session, nothing changes.
- **Arch: upgrade with a full `pacman -Syu`.** Files move between Swaydesk packages in this release, so a single 0.1.7 package installed over 0.1.6 (`pacman -S swaydesk-dock`) stops with "conflicting files".
- **Arch: `swaydesk-desktop` now needs paku 0.3.2 or later.** paku now brings `archlinux-contrib` itself. If you hold paku at 0.3.0 or 0.3.1 (`IgnorePkg`), let it update first. Otherwise `swaydesk-desktop` can't upgrade.

### Added

- **One package per component.**
  - **Bar items:** `swaydesk-calendar`, `-weather`, `-audio`, `-network`, `-bluetooth`, `-battery`, `-brightness`, `-caffeine`, `-system`, `-media`, `-clipboard`, `-osd` (the volume and brightness indicator) and `-language`.
  - **Window switcher:** `swaydesk-switcher`.
  - **Apps:** `swaydesk-theme-app` (Desktop Theme), `-displays`, `-help` and `-capture`.
  - **Session:** `swaydesk-session-menu`, `-lock`, `-keyring` and `-sessionmgr`.
  - **Theme tools:** `swaydesk-theme-tool` and `swaydesk-portal`.
  - **Groups:** `swaydesk-bar` brings every bar item; `swaydesk-apps` brings the four apps.
  - Each package brings only what it needs. The app grid alone no longer pulls in a file manager (it suggests one) or Python. Only the calendar brings Python, for the holidays; on Debian and Ubuntu, so does the lock screen's GTK 3 version. The screenshot panel (`swaydesk-capture`) now depends on grim, slurp and jq, which every screenshot needs.
- **A dock installed on its own starts with the file manager and a terminal**, instead of empty. It writes no pins file until you change the pins, and a terminal you install later shows up by itself.
- **User services for the components that keep running**, for when you install one on its own in another session (plain Sway, niri, Hyprland with uwsm): `swaydesk-dock`, `-drawer` (the app grid), `-notifd`, `-osd`, `-switcher`, `-displays` and `-clipboard`, each a `.service`, started with `systemctl --user enable --now swaydesk-dock.service`. No package enables them, and they never run inside the Swaydesk session. Beside a copy already running, the dock, the grid, the switcher, the displays and the indicator exit quietly; the notification service waits until the other one exits; for the clipboard, use the service or your own `wl-paste` lines, not both. Apps opened from the dock, the grid or a notification stay open when the service stops or restarts. On plain Sway, it's simpler to include the component's snippet instead (see below).
- **Opt-in snippets for plain Sway.** Each of those components, and the lock, ships `/usr/share/swaydesk/sway/config.d/50-<package>.conf`: add `include /usr/share/swaydesk/sway/config.d/50-swaydesk-dock.conf` (say) to your Sway config, and it starts the component's service with this Sway, adds its keys, and stops it when Sway exits (the lock's starts your swayidle instead). The bar items ship a Waybar module to paste in, `/usr/share/swaydesk/waybar/<package>.jsonc`. Nothing turns on by itself, and inside the Swaydesk session the snippets do nothing.
- **Caffeine outside the Swaydesk session no longer touches your own swayidle.** It used to replace it with one without timeouts, and turning caffeine off left you with ours until the next login. Now it holds an idle inhibitor (the new `swaydesk-caffeinate`, in `swaydesk-caffeine`), which swayidle and other idle managers respect. Inside the session, nothing changes.
- **`swaydesk-lock` with no arguments locks the screen**, so it works on its own: from a key binding, and as swayidle's `timeout` and `before-sleep`. It returns as soon as the screen is locked, or right away if it already was, as `swaylock -f` does, so it doesn't hold a suspend. `swaydesk-lock --help` shows the usage.
- **Cursor size.** Desktop Theme has a **Cursor size** list, below the icons, with only the sizes the cursor theme has; a choice applies at once. From a terminal: `swaydesk-theme cursor` lists them, and `swaydesk-theme cursor N` (16 to 96) sets one; it's `cursor_size` in `config.toml`. GTK 4 apps follow at once, and so do Qt 6 apps on Wayland, though some may show the plain arrow until they're reopened; GTK 3, Qt 5, Electron and X11 apps follow when reopened. Sway's own cursor follows with any cursor theme, and a seat line of your own in `50-local.conf` still wins after a reload.

### Changed

- **Every search field looks like the launcher's**: the clipboard, the app grid, the Desktop Theme app and Help. Same height, rounded corners, a magnifier in the accent colour, and one "Search…" placeholder. In every one of them, the first Esc clears the text and the second closes. Until now, Esc closed the clipboard history at once.
- **Arch: at the console (TTY), the English (US, intl., with dead keys) layout now has ç on AltGr+,**, as in the session, so a password with ç works there too. A new install gets it. On an existing one, run `sudo localectl set-x11-keymap us "" intl` once (the package brings the console keymap; the command only switches to it).
- **A component that can't find one of its helper scripts now says so**, once, on its error output: which script, where it looked, and which package to install.
- **Desktop Theme without a wallpaper:** with no wallpaper file (a standalone install, say), **Use the wallpaper's color** starts off instead of warning at every login. Once a wallpaper exists, it turns on by itself, unless you set it. With no GTK theme installed, the list now says so and suggests gnome-themes-extra, instead of "No theme found".
- **A screenshot or recording with a program missing says which one** ("Not installed: wf-recorder."), instead of "Could not find the focused screen."
- **`--help`** on `swaydesk-session-menu` and `swaydesk-lock` prints the usage and exits, instead of opening the menu or locking.
- **The notification service, when another one is already running** (mako, say), now says on its error output which program holds the name. It still waits, and takes over when that one exits.

### Fixed

- **The automatic accent colour** (Desktop Theme, **Use the wallpaper's color**) found no wallpaper when `XDG_DATA_HOME` was set to something other than `~/.local/share`. It now reads the same file the wallpaper and the lock screen use.
- **The system monitor's bar icon** now updates when its popup opens and closes. Before, the popup removed the icon's signal file instead of signalling it.
- **Started by its package name** (`exec swaydesk-osd-bar` on plain Sway), the volume and brightness indicator never showed: the volume changed, but no bar appeared. It, and every bar popup, now runs under the name the keys and icons look for.

## 0.1.6.1 — 2026-11-24

Install images only: the Debian 13 and Arch images of 0.1.6. The packages stay at 0.1.6.

### Install images

- **The installer requires a password of at least 4 characters for the first user.**
- They also bring the image changes listed under 0.1.6: no `/etc/calamares` left on the installed system on Debian 13 and Arch; on Arch, Portuguese formats with a zone in Brazil, the keyboard page starting on the US layout, and a GRUB menu without every firmware boot entry.

## 0.1.6 — 2026-11-24

A drag animation in the dock, a Desktop Theme app that keeps your choices, and a theme set from outside the session that reaches the running session. The install images come with 0.1.6.1.

### Added

- **The dock animates a drag**: a dragged icon lifts and follows the pointer, the others slide aside, and on release it glides into its place. This is off with `gtk-enable-animations=false`.

### Changed

- **Debian 13: a plain `apt install swaydesk-desktop` no longer pulls in a second polkit agent (ukui-polkit)**, which brought about 50 libraries (OpenCV and GDAL among them) and never ran under Sway. The polkit agent now comes first in the package's dependencies, so apt picks mate-polkit.

### Fixed

- **Desktop Theme keeps what you chose**:
  - A custom accent, set with `swaydesk-theme set … --accent #hex` or a theme's own accent, shows as its own "Custom" swatch, selected, and applying another style keeps it. Before, it opened as the nearest swatch, with Apply already lit.
  - Opening the app and closing it without touching anything no longer changes the applied variant.
  - The note about a `gtk.css` that isn't Swaydesk's, or about another desktop being installed, now shows when the app opens, not only after Apply.
  - With snapd's desktop integration installed, choosing adw-gtk3 shows a note: snap apps don't include it, and snapd will ask at every login to install a theme snap.
- **`swaydesk-theme set` run outside the session** (over ssh, from cron or a TTY) now writes the settings the running session reads. GTK 4 apps and the desktop portal follow at once. The bar and Sway itself pick it up at the next login, as the command says.
- **The lock screen** no longer logs `Gdk-CRITICAL` lines each time it locks.

### Install images

No new images come with 0.1.6. These changes reach them in 0.1.6.1:

- **Debian 13 and Arch:** the installer's files no longer stay in `/etc/calamares` on the installed system.
- **Arch:**
  - With a time zone in Brazil, the installed system's numbers and dates are in Portuguese, as on Debian.
  - The installer's keyboard page starts on the US layout.
  - The installed GRUB menu no longer lists every firmware boot entry: GRUB 2.16's BootNext entries are turned off.

### Upgrading from 0.1.5

- **On Debian 13, installed from the packages or from a Swaydesk image before 0.1.5**, a second polkit agent (ukui-polkit) and about 50 libraries it brought may be installed. `dpkg -l ukui-polkit` shows whether it is. They aren't used under Swaydesk. To remove the agent and its autostart file, run `sudo apt purge ukui-polkit`. Then `sudo apt autoremove` removes the packages nothing needs any more, on the whole system, not only these: read its list before you confirm.
- `swaydesk-theme set` from outside the session reaches a session opened after the upgrade; log in again once.

## 0.1.5 — 2026-11-23

ç and the accents in Chromium and Electron apps through fcitx5, on by default in the install images, and a lock screen that no longer uses swaylock, so a password with an accent unlocks it.

### Added

- **ç and accents in Chromium and Electron apps (fcitx5)**: on Wayland, Chromium, Chrome, Vivaldi, Brave and Electron apps (VS Code, Slack, Discord) ignore `~/.XCompose` and compose with their own table, so `'` + `c` gave `ć`. With `input_method = true` in `[enabled]` of `~/.config/swaydesk/config.toml` and the `fcitx5` package installed, the session starts fcitx5. Browsers opened with `--enable-wayland-ime --wayland-text-input-version=3` then give `ç`.
  - The setting is **off in the packages and on in the Debian 13 and Arch install images**, which ship `/etc/swaydesk/config.toml`, a new system-wide layer for `[enabled]` defaults. A key in your own `config.toml` always wins.
  - fcitx5 stays out of the way. Its shortcuts are off (Super+Space still switches the layout in Sway), and so are its tray icon and notifications. It uses the session's keyboard layout, and GTK apps keep composing on their own.
  - On Arch, the flag files that browser launchers read (`chromium-flags.conf`, `code-flags.conf`…) are created in `~/.config`, only for what's installed and only if missing. A browser installed in the middle of a session gets its file at the next login.
  - Nothing happens when another input method (IBus, for example) is configured or running. Set `input_method = false` to turn it off at the next login. On Arch that isn't enough: the known limitations of 0.2.6 have the command that's also needed.

### Changed

- **The lock screen no longer uses swaylock**, which has no dead keys: a password with an accent typed as `´` then a letter never unlocked it.
  - The lock tries Swaydesk's own lock first; on Debian 13 that is the GTK 3 version, now part of `swaydesk-session`. Its last resort is now **gtklock**, a dependency on every distribution.
  - If a lock stops without unlocking, another one takes over, so the desktop never shows in between.
  - If no lock can start, a critical notification says the screen is not locked.
- **The lock screen has its own login rules**, `/etc/pam.d/swaydesk-lock` (the same as the system login), so it no longer depends on swaylock's file.
- **The password field never goes through an input method**, even with fcitx5 or IBus running, so typed keys go straight into the field.
- **Wrong password**: the lock screen now shows everything the system says. On Arch, after three wrong passwords, that means "The account is locked due to 3 failed logins. (10 minutes left to unlock)", and the message stays on screen. The short wait after three misses now counts down ("Too many attempts: try again in N s").

### Fixed

- **Dragging a pinned icon in the dock** now follows the pointer: the icon used to run ahead of it, and a slow drag or a drop past either end of the dock stopped short of where you let go.

### Install images

- The Debian 13 and Arch images bring `fcitx5` and turn the input method on through `/etc/swaydesk/config.toml`, in the live session and on the installed system (see **Added**).

### Upgrading from 0.1.4

- After the upgrade, no Swaydesk package needs swaylock any more. It stays installed: sway only suggests it, so `apt autoremove` and `pacman -Qdt` leave it alone. If nothing else of yours uses it, remove it with `sudo apt remove swaylock` on Debian and Ubuntu, or `sudo pacman -Rns swaylock` on Arch.

## 0.1.4 — 2026-11-23

The accent color reaches GTK apps, apps in your autostart folder start with the session, desktops without a battery get the power profiles, and systems installed from the 0.1.3.x images boot again under Secure Boot after losing their boot entry.

### Added

- **Accent color in GTK apps**: the accent color, picked by you or taken from the wallpaper, now also colors GTK 3 and GTK 4 apps, through `~/.config/gtk-3.0/gtk.css` and `~/.config/gtk-4.0/gtk.css`. Every desktop reads those files, so Swaydesk writes them only when no other desktop session (GNOME, KDE Plasma…) is installed. A `gtk.css` you edited is left alone. In both cases, `swaydesk-theme set` prints a note, and so does Desktop Theme when you apply a theme, in the message at the top of the window.
- **adw-gtk3**: `swaydesk-desktop` now brings the `adw-gtk-theme` package (the [adw-gtk3](https://github.com/lassekongo83/adw-gtk3) theme, which follows the accent color), and new accounts use `adw-gtk3-dark` when the Mint-Y theme isn't installed. The adw-gtk3 family is in Desktop Theme. On Arch it comes from the `extra` repository. On Ubuntu with snapd-desktop-integration (Ubuntu Desktop), new accounts get `Adwaita-dark`, as in 0.1.3.1, instead of `adw-gtk3-dark`: snaps don't have adw-gtk3, and snapd asked at every login to install a third-party theme snap ("Some required themes are missing") and opened a password dialog when a snap app started. adw-gtk3 is still installed and selectable in Desktop Theme; choosing it brings snapd's prompt back. To bring Adwaita back after trying adw-gtk3, pick Adwaita (Dark) in Desktop Theme.
- **Power profiles on desktops**: on a computer without a battery, the System popup has a **Power profile** row with the profiles power-profiles-daemon offers. The battery popup, which has the same buttons, doesn't show up without a battery. Set `power_profiles_in_system` in `config.toml` to `"always"` to have the row on laptops too, or `"never"` to hide it; the default, `"auto"`, shows it only without a battery.
- **Window animations on SwayFX 0.6**: `animation_duration_ms` in `[effects]` (0 to 5000, default 0, off) sets the length of SwayFX's open and close animations. It needs SwayFX 0.6: on 0.5, any value above 0 is a config error that Sway's error bar shows, and the rest of the config still loads.
- **Language packs on Ubuntu**: on Ubuntu and Linux Mint installed from the packages, a one-time notice shows the command that installs GTK's translations for your language (`sudo apt install language-pack-gnome-<lang>`), so the file chooser and GTK's dialogs aren't left in English. It doesn't show for English, or when the pack is already installed.
- **Apps in the autostart folder**: apps in `~/.config/autostart` and `/etc/xdg/autostart` (Nextcloud, Dropbox, a `.desktop` file you put there) now start in the Swaydesk session, through systemd, and close at logout. Entries for what Swaydesk already runs, or that clash with it, are skipped in the Swaydesk session only: blueman, nm-applet, the polkit agents, xapp-sn-watcher, Ubuntu's update-notifier, Mint's touchegg (Sway already handles the 3- and 4-finger gestures), im-config's `im-launch`, and pulseaudio when PipeWire is the sound server. GNOME, KDE or Cinnamon on the same account still start them. To use IBus or fcitx5 in Swaydesk, start it from `~/.config/sway/config.d/50-local.conf` (`exec ibus-daemon -drx` or `exec fcitx5 -d`); fcitx5's own autostart entry still works. To turn it off, set `autostart = false` in `[enabled]` of `~/.config/swaydesk/config.toml` (a file from an earlier version doesn't have the key, which means on: add the line). To skip a single app, the usual rule applies: a copy in `~/.config/autostart` with `Hidden=true`. On Linux Mint, this means Mint's own update manager (mintupdate) now also starts in the Swaydesk session, and `update_notifier = false` doesn't turn it off: untick it in Cinnamon's Startup Applications (that turns it off in Cinnamon too; to hide it in Swaydesk only, put a copy of its entry in `~/.config/autostart` with `NotShowIn=sway;`).
- **Arch: the update window runs `paku maintain`**: the Arch news, then the full upgrade (official repositories, the AUR and Flatpak), then cleanup: orphan packages, unused Flatpaks, the package cache, `.pacnew` files, a check for a newer kernel and the services to restart. Every step that removes or changes something defaults to No. The login screen and your session are never restarted; when a reboot is needed, a line says so. Firmware updates stay a separate step after it.
- **The login screen's messages go to the system journal**: `sudo journalctl -t swaydesk-greeter` (or without sudo in the `adm` or `systemd-journal` group), on every distribution. Before, nothing it logged was kept anywhere, so a session that failed to start left no trace. Passwords are never logged, and a user name typed in **Other user…** is replaced by `<user>` in the logged errors.

### Changed

- **Window borders are 3 px instead of 2**, on tiled and floating windows. A window alone on its workspace still has none, and the focused one still stands out by its color. A `default_border` of your own in `~/.config/sway/config.d/50-local.conf` still wins.
- **The search and password fields look alike**: the lock screen's password field is no longer a pill and takes the style of the app grid's and the clipboard's search fields (8 px corners, a thin border, the accent color on focus), and the launcher's (rofi) search field gets the same border, always in the accent color since it always has the focus. In the app grid and the clipboard, the magnifier now sits as far from the text as in the launcher.
- A new account's `~/.config/sway/config.d/50-local.conf` now comes with its comments in the session's language (English, Portuguese or Spanish); it always came in Portuguese. An existing file is never touched.
- On Debian and Ubuntu, `swaydesk-desktop` also brings the new `swaydesk-efi` package, which keeps the firmware's fallback boot path working under Secure Boot on systems installed from a Swaydesk image (see **Fixed** and **Upgrading from 0.1.3.x**). On any other system, including one that only added the Swaydesk repository, it does nothing: it never touches the ESP, the boot entries or another system's files. To turn it off: `sudo mkdir -p /etc/swaydesk && echo off | sudo tee /etc/swaydesk/efi-fallback`. To see why it did or didn't act on a system, run `sudo SWAYDESK_EFI_VERBOSE=1 /usr/libexec/swaydesk/swaydesk-efi-fallback`.
- On Debian and Ubuntu, the new `swaydesk-dpkg-includes` package keeps Swaydesk's translations on systems whose dpkg drops them (see **Fixed**). It only adds a dpkg filter for Swaydesk's own translation files.
- **Arch: `swaydesk-desktop` depends on paku** (0.3.0 or later), the pacman and AUR wrapper Swaydesk uses for updates, from the Swaydesk repository, and on `archlinux-contrib` (for the services check). paku uses paru, yay or pikaur if one is installed (or the one named in `~/.config/paku/config`), and pacman alone otherwise. Swaydesk still never installs an AUR helper.
- **Your settings folders are now called `swaydesk`**: `~/.config/swaydesk`, `~/.local/share/swaydesk` and `~/.local/state/swaydesk` (they were `sway-desktop`), and the Waybar folder `~/.config/swaydesk-desktop/waybar` moves to `~/.config/swaydesk/waybar`. They move at the first login after the upgrade, never in the middle of a session, and the old names stay as links: the old paths keep working through them, with nothing to do. The cache starts over in `~/.cache/swaydesk`. See **Upgrading from 0.1.3.x**.
- The READMEs and the site now say it plainly: Swaydesk is an independent project built on top of [Sway](https://swaywm.org), not affiliated with, or endorsed by, the Sway project or its developers.

### Fixed

- **The dock under SwayFX 0.6** never showed up: SwayFX stops redrawing a panel that is almost entirely off screen, and the dock's slide-in started from there. It now keeps a small part on screen while it slides, and nothing is left on screen once it's hidden.
- **The app grid gone after login, or Super doing nothing**, when another user on the same computer had the app grid or the lock screen running: Swaydesk's scripts mistook that user's processes for yours. Every process lookup now sees only your own. The app grid also restarts by itself if it stops, like the dock already did.
- **Bluetooth asking for the administrator password at every login** on Debian and Ubuntu, for an account outside the `sudo` and `netdev` groups: blueman's KillSwitch plugin is now off in the Swaydesk session. Turning Bluetooth on in the popup now also lifts a software block (the airplane-mode key, `rfkill block`) without a password.
- **Desktop Theme lost outside changes**: with anything pending in the window, a change made outside it (`swaydesk-theme set` in a terminal, the automatic light/dark switch) was ignored, and **Apply** reverted it. Now the fields you didn't touch in the window follow the change, and only the ones you edited stay.
- **Swaydesk in English on minimized Ubuntu** (the server and cloud images), whose dpkg drops every package's translations: Swaydesk now keeps its own. The other packages' translations, the language packs' included, come back with `sudo unminimize`, and on such a system the language-pack notice shows `sudo unminimize` first.
- **No boot under Secure Boot after losing the boot entry**, on Debian 13, Debian testing and Ubuntu systems installed from the 0.1.3.x images: the firmware's fallback path (`EFI/BOOT/BOOTX64.EFI`) held GRUB, which Secure Boot rejects, so a firmware reset or the disk moved to another PC left the system unable to boot. The fallback path now holds the signed shim, with everything needed to boot and recreate the entry. Debian 13 and Debian testing systems get the fix with the upgrade; Ubuntu systems with the next GRUB or shim update (see **Upgrading from 0.1.3.x**).
- **The keyboard layout's name** in the corner of the login screen and on the lock screen is now in the system's language ("Português (Brasil)", "Portugués (Brasil)" instead of "Portuguese (Brazil)"), from xkeyboard-config's own translations. On Ubuntu and Mint these come with the language pack (`language-pack-pt-base`, `language-pack-es-base`); without it, the name stays in English.
- **The date on the login screen and the lock screen** follows the same language as the session's clock: the `locale` key in `~/.config/swaydesk/config.toml` (for the lock screen) or in `/etc/swaydesk-greeter/config.toml` (for the login screen), if set; otherwise `LC_ALL`, `LC_TIME`, then `LANG` (on the login screen, from `/etc/locale.conf` or `/etc/default/locale`). The login screen used to read only `LANG`. An `LC_TIME=C.UTF-8` you set on purpose still gives ISO dates. If the chosen language isn't generated on the system, the date now uses the language of the screen's texts instead of the C format. On Arch, after editing `/etc/locale.conf` by hand, run `sudo locale-gen`.
- Arch: the system's language, from `/etc/locale.conf`, is now enabled in `/etc/locale.gen` and generated when `swaydesk-desktop` is installed or upgraded. Before, a language that wasn't generated left the session in English.

### Install images

- **Images only for Debian 13 and Arch from 0.1.4 on**: Ubuntu 26.04 and Debian testing install through the packages, from the Swaydesk repository on a system you install yourself (Debian testing is best effort). Systems installed from the 0.1.3.x Ubuntu and Debian testing images keep getting Swaydesk's updates from the repository, the Secure Boot fix included (see **Upgrading from 0.1.3.x**).
- **"Swaydesk" in the boot menu**: on the Debian 13 image, the firmware's boot entry and the GRUB menu are named Swaydesk, and the boot files live in `EFI/swaydesk`, through every later GRUB update. Next to a plain Debian or Ubuntu on the same disk, each system keeps its own folder.
- **Secure Boot fallback**: on the Debian 13 image too, the firmware's fallback path holds the signed shim, so the installed system boots with Secure Boot even after it loses its boot entry, and the entry comes back by itself. Before, the fallback path held GRUB, which Secure Boot rejects.
- The Debian 13 image is about 8% smaller (xz compression, as the 0.1.3.x Debian testing image used); the live session takes about 4 seconds longer to start (42 s instead of 38 s from a USB stick).

### Upgrading from 0.1.3.x

- **Debian 13 and Debian testing installed from a Swaydesk image**: the Secure Boot fix arrives with `apt upgrade`, and there's nothing to do.
- **Ubuntu installed from a Swaydesk image**: the Secure Boot fix arrives with the next GRUB or shim update; to have it now, run `sudo apt install --reinstall grub-efi-amd64-signed shim-signed`. Everyday booting isn't affected either way: only a system that loses its boot entry needs the fix. That GRUB update moves the boot entry to `EFI/swaydesk`, still one "Swaydesk" entry, and the old `EFI/ubuntu` folder stays unused. You can remove it by hand, but only if no other Ubuntu or Linux Mint is installed on the same disk, since they use that same folder; `sudo efibootmgr -v` shows which entries point at it.
- **Arch, if you installed pacu**: it's now called paku, and pacu is gone from the Swaydesk repository. Run `sudo pacman -Syu paku` and answer `y` to remove pacu. `swaydesk-desktop` brings paku in any case.
- **GTK theme**: existing accounts keep the theme they had, such as `Adwaita-dark`. To have the accent color in GTK 3 apps, pick **adw-gtk3** in Desktop Theme.
- **Settings folders**: the session open while you upgrade keeps using the old folders; they move at the next login. If an old and a new folder both exist with an item of the same name, nothing moves: the old folder stays in use and the session log says so (`grep kept: ~/.local/state/sway/sway.log`); merge them by hand to switch. Going back to 0.1.3.x needs nothing, since it reads the old names through the links. The old `~/.cache/sway-desktop` can be deleted.
- **Ubuntu installed from the packages**: to have GTK's own texts (the file chooser, the dialogs) in your language, run the command from the login notice, `sudo apt install language-pack-gnome-<lang>`, such as `language-pack-gnome-pt`. On a minimized Ubuntu, run `sudo unminimize` first.

### Known limitations

- With adw-gtk3 on Debian 13 (GTK 4.18), plain GTK 4 apps that don't use libadwaita (such as `gtk4-widget-factory`) show adw-gtk3's light style even with a dark theme. libadwaita apps (most GNOME apps, such as Text Editor) and GTK 3 apps are dark. On Ubuntu 26.04 and Arch they all follow the dark style.
- With another desktop installed next to Swaydesk, the accent color doesn't reach GTK apps, since the files it needs would color that desktop too.
- On Debian 13, a new account's first login still asks for the keyring password once; that comes from a gnome-keyring 48 bug, fixed in Debian 14.
- With GNOME or KDE open on another VT at the same time as Swaydesk, they share one systemd user environment: while Swaydesk is open, that desktop's autostart also skips blueman and nm-applet, and an app it starts after your Swaydesk login closes when you log out of Swaydesk.

## 0.1.3.1 — 2026-11-22

A bug-fix release for the keyboard and the install images: `ç` on US International, accents in GTK 4 apps, the system keyboard reaching existing accounts, and the Arch installer from a USB stick.

### Fixed

- With the US international keyboard, `'` + `c` now gives `ç` (and `'` + `C` gives `Ç`) in GTK, Qt and terminal apps and at the login screen: the session creates `~/.XCompose` with `include "%L"`, so the other accents keep working. A `~/.XCompose` of your own is never touched.
- A system keyboard change (`localectl`, `dpkg-reconfigure keyboard-configuration`) now reaches existing accounts at their next login, as long as the keyboard block in `~/.config/sway/config.d/50-local.conf` hasn't been edited. The login screen and new accounts follow it too, including `localectl` on Arch and Ubuntu 26.04. On Debian and Ubuntu, `sudo dpkg-reconfigure keyboard-configuration` is the change that survives a reboot.
- On Sway without an input method, the accents (`'` + `e`, `~` + `a`, `^` + `o`…) work again in GTK 4 apps such as Text Editor and GNOME Software: the session uses `GTK_IM_MODULE=simple` when no input method (ibus, fcitx) is set up. Anyone using an on-screen keyboard through the input method can put `export GTK_IM_MODULE=wayland` in `~/.profile`.
- `~/.local/bin` is in the session's PATH on every distro (Arch has no `~/.profile`, and Debian's only adds it if the folder already exists), so scripts placed there run from rofi, the dock and the terminal. The folder is created at login. The PATH is not passed to systemd or D-Bus, so the next GDM login still reads `~/.profile`.

### Install images

- In the installer of every image, with the **English (US, intl., with dead keys)** layout, `'` + `c` now gives **ç** (and `'` + `C` gives **Ç**), as on Windows. Before, it gave ć, from the keyboard page's test field onwards. Other dead keys are unchanged.
- Arch image: the installer no longer stops at once with "The source filesystem /run/archiso/bootmnt/arch/x86_64/airootfs.sfs does not exist" when the image was copied to RAM at boot, as on a USB stick in a PC with 4 GB or more free.
- Arch image: the installer no longer writes Debian's `/etc/default/keyboard`, so a keyboard changed later with `localectl` now reaches the login screen. Systems already installed keep that file, and the package update above handles them.
- Swap is zram, half the RAM with zstd, on all four images. The Arch image installed a system with no swap at all; on Debian and Ubuntu, zram was capped at 4 GiB with lz4 or lzo-rle. Ubuntu keeps its small swapfile as a fallback.
- The Debian 13 and Debian testing live sessions boot about a minute faster: they no longer rebuild the library cache on every boot (the desktop came up in 141 s instead of 196 s from a USB stick).

## 0.1.3 — 2026-11-21

The accent color now follows the wallpaper, the icon theme can be chosen, Swaydesk speaks Spanish, Debian testing gets packages and Arch gets its own update notice. The install images bring an app store.

### Added

- **Accent color from the wallpaper**, on by default: Swaydesk picks the Papirus color closest to the wallpaper's main color, and changes it with every new wallpaper, the daily one included. Desktop Theme has a **Use the wallpaper's color** switch, and picking a color yourself turns it off. A wallpaper without color gives the default accent. In `~/.config/sway-desktop/config.toml` it's `accent_auto`. On upgrade it turns on only if you still have the default accent, so a color you picked stays.
- **Choose the icon theme**: Desktop Theme has an **Icons** list, with a strip of each theme's icons. On the command line, `swaydesk-theme icons` lists them and `swaydesk-theme icons NAME` changes only the icons; `set` and `pick` take `--icons NAME`. With icons other than Papirus, the ones a theme lacks (Help, the dock, the popups) come from Papirus, Adwaita or Breeze, and the folders don't take the accent color. The preview card shows the chosen theme's folders.
- **Spanish**: the desktop, the app menus and the optional login screen, for any Spanish locale (es_ES, es_MX, es_AR…). The long date reads "viernes, 20 de noviembre".
- **Debian testing** (forky): packages in the `Debian_Testing` repository. Like Arch, it's a rolling release: Swaydesk is tested on it at every release, but updates to the distribution itself may need fixes afterwards. See the [install page](https://swaydesk.nielsonrolim.com/en-us/install/).
- **Update notice on Arch**: Swaydesk checks for updates in the background and shows their count in the bar, with a notification when there is something new. It covers the official repositories, the AUR (through paru or yay, if you already have one installed), Flatpak apps and firmware (fwupd). A click, or the notification's **Update** button, opens a terminal with the update; nothing is updated on its own. On Arch, GNOME Software's own update checks come turned off, since the notice covers them. To turn the notice off, set `update_notifier = false` in `[enabled]`; to hide only the icon, `updates = false` in `[enabled.bar]`. See [Updates on Arch](https://swaydesk.nielsonrolim.com/en-us/guide/config/#updates-on-arch).

### Changed

- `swaydesk-archive-keyring` 2026.11.20 adds the Debian testing repository. The keyring `.deb`'s sha256 changed on Debian 13 and Ubuntu 26.04 too; the install page has the new values. If you installed through the keyring `.deb`, apt updates it and there's nothing to do.
- When an app asks to restart or shut down, such as GNOME Software's **Restart & Update**, Swaydesk now asks first, with a 60-second countdown, **Restart now** and **Cancel**, as GNOME does. Before, it restarted at once. Cancelling installs nothing and the update stays downloaded.
- If you customized `/etc/pam.d/greetd` (a fingerprint reader, a security key), make that change in `/etc/pam.d/swaydesk-greeter`: the login screen's sessions now use that file.

### Fixed

- After logging out and back in quickly, Waybar could take up to 2 minutes to appear, and the file chooser and screenshots through the portal hung meanwhile. The previous session left the portal's start pending. Now the new login restarts the stuck portals, and the previous session's cleanup no longer erases the new session's environment.
- Shutting down with an update pending (GNOME Software 50 or later: Ubuntu 26.04, Debian testing) now restarts, installs the update and then powers off, as on GNOME. Before, it powered off directly and the update was installed only at the next boot. On Debian 13 (GNOME Software 48) it shuts down as before, and the update is installed at the next boot.
- Every Help card now has an icon with any icon theme; some were blank under Adwaita, Yaru, Papirus or Breeze. Desktop Theme has its own icon (`org.swaydesktop.Theme`), which shows with any icon theme.
- A theme or color change keeps the icon theme you chose, such as Yaru. Before, it went back to Papirus, and with the accent color following the wallpaper, that would have happened with every new wallpaper.
- In Desktop Theme, the default accent color (#199ca8) is no longer taken for the nearest swatch: changing only the style keeps it, and picking that swatch can be applied.
- If the wallpaper file is missing, a theme change no longer opens Sway's error bar ("unable to access background file"): the plain background comes back.
- After logging out of another desktop and into Swaydesk, apps no longer take that desktop's theme or light/dark style through the portal.
- `swaydesk-theme list`, `current`, `families`, `colors` and `icons` piped into a command that stops early, such as `head`, no longer print a Rust panic (broken pipe).
- With the packages, the theme's error messages (`swaydesk-theme` and the Desktop Theme app) point to `swaydesk-theme colors`, `families`, `list` and `icons`, and so does its usage line; they pointed to `sway-theme`, which with the packages isn't on the PATH.
- On Debian testing, the desktop opened from the login screen came up in English and without unlocking the keyring: testing's greetd changed its PAM file. `swaydesk-greeter` now brings its own PAM service, `/etc/pam.d/swaydesk-greeter`, on Debian and Ubuntu as already on Arch. Nothing changes on Debian 13 and Ubuntu 26.04.
- Arch: the gtk portal starts through a drop-in on its systemd unit, without dbus-broker's "Ignoring duplicate name" warning at every login. Debian and Ubuntu are unchanged.

### Install images

- **App store**: GNOME Software with Flathub, on the four images. On Debian and Ubuntu it also installs and updates the distro's packages and the firmware; on Arch it handles Flatpak apps, and the update notice handles the rest.
- **Debian testing image** (`swaydesk-0.1.3-debiantesting-amd64.iso`): a live and installer image on Debian testing (forky), built like the Debian 13 one: the same installer, the app store (GNOME Software with Flathub, Debian's packages and firmware updates), English, Portuguese and Spanish, and the NVIDIA driver under Secure Boot. The installed system follows testing (`testing`, `testing-updates`, `testing-security`), so its packages keep moving; for a stable system, use the Debian 13 image.
- **Spanish** in the installer, on its codecs page and in the notices after the install, and offline in the live session.
- **NVIDIA under Secure Boot on Debian**: with Secure Boot on, the codecs and drivers box now installs the NVIDIA driver too, signed with a key of the computer. After the first login a notice asks you to run `sudo swaydesk-extras`, which shows a one-time password of 8 digits, and at the next restart you enroll the key on MokManager's blue screen with that password. Before, the driver was left out until you turned Secure Boot off.
- On Debian and Ubuntu, the installer's keyboard test field now follows the layout you pick. In 0.1.2 that worked only on Arch.
- On Ubuntu, the screen shown while updates install at restart is in the installed system's language (Portuguese or Spanish; English otherwise).

### Known limitations

- Debian testing and Arch are rolling releases: Swaydesk is tested on them at every release, but updates to the distributions themselves may need fixes afterwards.
- The Debian testing image is a snapshot of its build day: after a new testing kernel, the NVIDIA driver (DKMS) can lag behind for a while. It has no HP printer drivers (`hplip`, not in testing right now); install them with apt when they return.
- In the installer, a Latin American Spanish locale (es_MX, es_AR…) preselects the Spain keyboard layout; pick **Spanish (Latin American)** by hand. The date and number formats follow the location detected from your network, not the language you pick.
- In Spanish, the keyring's password prompt on the first login is partly in English; that text comes from gnome-keyring.
- On Ubuntu, the progress line of the screen shown while updates install at restart ("55% complete") stays in English; it comes from PackageKit.

## 0.1.2 — 2026-11-19

A bug-fix release.

### Fixed

- On a minimal or server install of Ubuntu 26.04, `apt install swaydesk-desktop` no longer pulls in the whole GNOME desktop and gdm3. `swaydesk-desktop` now depends on a polkit agent (mate-polkit or lxpolkit), which the session needs anyway. It's installed even if you use another agent or turn it off with `polkit_agent = false` in `[enabled]`.
- On such a minimal or server install, if an earlier `apt install` already brought in GNOME and gdm3, upgrading doesn't remove them. To remove them and log in through the Swaydesk login screen (`swaydesk-greeter`), run this as one line from a text console (Ctrl+Alt+F3, then log in) or over SSH, not from a terminal in the graphical session, since removing gdm3 ends that session: `sudo apt purge gdm3 gnome-shell && sudo apt autoremove && sudo systemctl enable greetd`. Review the list apt shows before confirming each step, then reboot. greetd can only be enabled once gdm3 is gone, and until then no login screen starts.
- With a single keyboard layout, the layout indicator now stays hidden after a Sway reload, a theme change or a virtual keyboard. Before, it came back showing the layout, or as an empty gap.
- Record Screen and Screenshot have their own icons, which show with any icon theme. Record Screen was a plain dot in Papirus.
- The dock no longer shows a pinned app that isn't installed, since clicking it opened nothing. The pin stays in your list and comes back when the app is installed.
- If your dock still pins Nemo and Nemo isn't installed, the next login pins your file manager in its place.

### Install images

- The live session's dock pins the file manager (it pinned Nemo, which the images don't have), Desktop Theme, Displays and Help, then the installer.
- On the installer's keyboard page, the test field now types with the layout you pick.
- After `sudo swaydesk-extras` installs everything, the codecs notice closes by itself.

## 0.1.1 — 2026-11-18

A bug-fix release.

### Fixed

- After logging out and in again, apps no longer wait 120 s for the gtk portal, and libadwaita apps keep the dark style. `swaydesk-desktop` now starts the gtk portal directly. It takes effect after a full logout or a reboot following the upgrade. It applies to every session on the machine, and in other desktops it starts the same portal they already use.
- The login screen no longer starts the desktop portals for its own user, which logged "Failed to start xdg-desktop-portal-gtk.service" in the journal.
- With a single keyboard layout, the bar no longer leaves an empty gap where the layout indicator was. With two or more layouts, the indicator shows up. If you add a layout while logged in, it appears after a layout switch (on Debian and Ubuntu, sometimes only after the second) or at the next login.

## 0.1.0 — 2026-11-16

The first release. Swaydesk is a desktop session for [Sway](https://swaywm.org). Each component is a native program in Rust and GTK 4, and they all share one theme.

### Supported systems

- Debian 13, Ubuntu 26.04 and Linux Mint 27: packages from the `home:nielsonrolim` repository on the Open Build Service, signed with the project's key, plus `swaydesk-archive-keyring` to keep the key and the source up to date.
- Arch Linux: packages from the same repository. `pacman -Syu swaydesk-desktop` installs the whole session and asks no provider questions.
- x86_64, with an Intel, AMD or NVIDIA graphics card with a Wayland driver.

### What's in it

- **Bar and popups** (`swaydesk-widgets`): Waybar modules with popups for audio, network, Bluetooth, battery, brightness, media, weather, calendar, caffeine and system. Also the Alt+Tab switcher, the volume and brightness on-screen display, and the clipboard history.
- **Dock** (`swaydesk-dock`): pinned and running apps, auto-hide, right-click menu.
- **App grid** (`swaydesk-drawer`): a full-screen grid with groups, search, files and a calculator.
- **Launcher**: rofi (Alt+Space in the Swaydesk profile), with apps, open windows, clipboard history and web search. One click opens an entry, and a click outside closes it.
- **Notifications** (`swaydesk-notifd`): toasts, history and do-not-disturb.
- **Screenshot and recording** (`swaydesk-capture`): panels for area, window and screen.
- **Theme** (`swaydesk-theme`): the Desktop Theme app sets the accent color, light or dark mode and the icons, and applies them to GTK, Qt, Sway, Waybar and rofi.
- **Session** (`swaydesk-session`): lock screen, session menu, keyring unlock and session services.
- **Help** (`swaydesk-widgets`): a window with the Sway shortcuts in use and a card per desktop app. It also switches the shortcut profile and opens your shortcuts file: in a graphical text editor (the packages recommend gnome-text-editor) or, without one, in an editor in the terminal.
- **Displays** (`swaydesk-theme`): arrange the screens on a map and set resolution, refresh rate, scale, rotation and on/off; a change is undone by itself after 15 s unless you keep it. Each set of monitors gets its own profile, applied automatically when you plug or unplug a screen, and the internal screen turns off with the lid closed and an external one on. The app opens on the screen you are on, and Undo puts back the workspaces of a screen you had turned off.
- **Login screen** (`swaydesk-greeter`): an optional greeter for greetd, in the look of the lock screen. Logging in through it unlocks the keyring with your login password (on Debian 13, see Known limitations for the first login).
- **SwayFX on Arch** (optional, from the AUR): rounded corners, shadows and window blur, set in the `[effects]` section of `~/.config/sway-desktop/config.toml`. SwayFX is third-party and outside the project's support.

### Make it yours

- **Shortcut profiles**: Swaydesk, i3, Hyprland, niri and dwm (dwm uses Alt as the modifier, as dwm does), all with 9 workspaces. Pick one in the Help, where it applies at once, or with `shortcuts` in `~/.config/sway-desktop/config.toml` followed by `swaymsg reload`; either way, no need to log out.
- **Your own shortcuts**: `~/.config/sway/config.d/50-local.conf`, created at your first login and read after the profile, with commented examples to change, remove and add a shortcut. The Help shows the result. See [Customize shortcuts](https://swaydesk.nielsonrolim.com/en-us/shortcuts/#customize-shortcuts).
- **Turn components off**: the `[enabled]` section of `config.toml` turns off the dock, the app grid, the Alt+Tab card, notifications, the on-screen display, the clipboard history, the night light, the daily wallpaper, the polkit agent, the update notifier, the automatic screen profiles and single bar modules. A mistake in the file never turns anything off. Changes apply at the next login.

Your settings live in `~/.config/sway-desktop/`, and package updates never overwrite them.

### Known limitations

- Blur behind the bar, the dock and the popups (`layer_blur`) is off by default. In a VM it left visual glitches; it hasn't been tested on a real GPU yet.
- No Debian testing packages yet. (Packages since 0.1.3.)
- Debian 13: on each user's first login, the keyring asks for your password once, after a notification that explains it. From the next login on, it unlocks by itself. gnome-keyring 48 creates the login keyring but doesn't publish it on D-Bus ([gnome-keyring#137](https://gitlab.gnome.org/GNOME/gnome-keyring/-/issues/137), fixed upstream in 51.0; Debian 13 ships 48), so Swaydesk restarts the daemon, and the unlock from the login is lost. Ubuntu 26.04 and Arch are not affected.
