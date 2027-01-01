# Usage

- [Windows](#windows)
- [Linux](#linux)
- [Browser](#browser)
- [Installing apps](#installing-apps)
- [Developing with adb](#developing-with-adb)
- [Options](#options)
- [Frame rate](#frame-rate)
- [Keyboard and bar on the screen](#keyboard-and-bar-on-the-screen)
- [A hole or a notch in the screen](#a-hole-or-a-notch-in-the-screen)
- [Photos](#photos)
- [Rotation, full screen and keys](#rotation-full-screen-and-keys)
- [Game mode and graphics](#game-mode-and-graphics)
- [Web pages in apps](#web-pages-in-apps)
- [Files, disk and memory](#files-disk-and-memory)
- [Snapshots](#snapshots)
- [More than one device](#more-than-one-device)
- [What Tinydroid does not do, and why](#what-tinydroid-does-not-do-and-why)
- [When something goes wrong](#when-something-goes-wrong)
- [Measurements](#measurements)
- [Limitations](#limitations)
- [Patents](#patents)

Most settings are in Settings, on the home screen. What you change often is behind the three dots below the picture, above any app: open an APK, full screen, rotate, the network, FPS, game mode and the keys for games. Settings opens from there as well. They are kept in the folder `storage`, together with the apps and their data. Language, region, time zone and the way of counting hours are those of the computer until you choose others there.

## Windows

You need 64-bit Windows 10 (1803) or newer.

Unpack the whole ZIP into a folder and start `tinydroid-v<version>.exe`. The program is not signed, so Windows may show "Windows protected your PC" the first time: choose "More info", then "Run anyway".

### A virus warning

Windows Defender, and sometimes other scanners, may report the ZIP as `Trojan:Script/Wacatac.B!ml`. The `!ml` ending marks a detection from Defender's machine-learning heuristic, not a match against a known virus, and `Wacatac.B!ml` is a result it often returns for new programs that are not code-signed. Tinydroid is unsigned, and it translates and runs code through its own loader, which such a heuristic can take for a packer.

A heuristic like this can be wrong, so it is worth checking rather than trusting either way. The source is public: you can read it, or [build the program yourself](building.md) from sources you control. You can also upload the download to a service such as [VirusTotal](https://www.virustotal.com) and see what the range of engines reports. Up to 0.11.1 the ZIP also had our own test app in it, which asks for nearly every permission; some scanners took it for malware. It is a download of its own now, for the self-check. Code-signing the Windows build would stop this, but it costs money and is not planned for now.

Drag an `.apk`, `.xapk`, `.apks`, `.apkm`, `.apk+` or a `.zip` with APKs into the window to install it. Other files go to the Download folder of the device. The buttons below the picture are Back, Home and, on the right, three dots with the quick settings. There you can also keep all apps off the network.

Everything lies in the folder of the program. `image` is Android, `storage` has the apps, their data and the log `tinydroid.log`. If that folder cannot be written to, the data goes to `%LOCALAPPDATA%\Tinydroid`. To update, put the new program into the old folder and start it. To uninstall, delete the folder.

## Linux

You need x86-64 and glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36). A program that you have built yourself also needs a glibc that is not older than on the computer where it was built.

Versions after 0.11.5 have a window: run `./tinydroid`, and it opens with the home screen. Drop an APK on it to install and open it. The buttons below the picture are Back, Home and, on the right, three dots with the quick settings, such as full screen and rotation. Apps may use the network, unless you turn that off there or say `--offline`.

The window speaks X11 by itself and needs no toolkit. On a desktop with Wayland it runs through Xwayland, which nearly all of them have. Sound goes through ALSA, which PipeWire and PulseAudio answer as well. The choice of a file and the question before an app opens your browser need `zenity` or `kdialog`. Input methods for Chinese, Japanese and Korean do not work in it yet; they do in the page.

On a computer without a display, with 0.11.5 and older versions, or if you prefer it, the screen is a page that only this computer can open:

    ./tinydroid --serve 8080                          # the screen is at http://localhost:8080
    ./tinydroid --serve 8080 --net                    # apps may use the network
    ./tinydroid --serve 8080 --net --adb              # and adb can connect
    ./tinydroid --serve 8080 --app app.apk            # install an APK for this run only
    ./tinydroid --serve 8080 --share ~/Documents      # apps see that folder as /sdcard/Computer

Files that you drop on the page go to the Download folder of the device, APKs are installed. What you copy into `storage/data/app` is installed as well. `storage` is made next to the program, or at the top of the source tree if the program was started from `target`.

With `--serve`, apps have no network unless you say `--net`. The Wi-Fi of the device has a switch in Settings, for trying what an app does when it loses its network. It stays as it is until somebody turns it on again.

## Browser

The same runtime also exists as WebAssembly. It interprets all code, so it is much slower, and it has no network. [building.md](building.md#webassembly) says how to put the page together.

## Installing apps

Native libraries of an app have to be there for arm64-v8a. Apps without native code always fit.

An app comes in through the window, through `adb install`, or from a store inside the device. [F-Droid](https://f-droid.org) works: download its APK and install it like any other. Apps that install or remove others always ask you first.

Of an app that consists of several APKs, only the parts for the processor, the density and the languages of the device are installed. OBB files go to `Android/obb`. An update keeps the data of an app if both versions are signed with the same key. An app that is signed only in the old way, from before Android 7, cannot be updated in place: it has to be uninstalled first, and its data goes with it.

An app sees the other installed apps that the `<queries>` of its manifest ask for, and the one that installed it, as on a phone. It sees all of them if it declares `QUERY_ALL_PACKAGES` or was made for an older version than Android 11. What other apps can do for it, opening a link or taking a shared text, works in any case.

## Developing with adb

Take `adb` from the Android SDK Platform-Tools. On Windows, Tinydroid listens on port 5555 (`--no-adb` turns that off). On Linux add `--adb`.

    adb connect localhost:5555
    adb install -r app-debug.apk
    adb shell am start -n org.example.app/.MainActivity
    adb logcat

Android Studio, Gradle, Flutter and React Native find the device as soon as `adb` is connected. If your app has native code, build it for arm64-v8a, which is the only processor that the device announces.

| | |
|---|---|
| Files | `push`, `pull`, `run-as` |
| Packages | `install`, `install-multiple`, `uninstall`, `pm`, `cmd package` |
| Tests | `am instrument`, if the test is signed with the same key as the app. A helper that tests nobody but itself and works with `UiAutomation`, as [Maestro](https://maestro.dev) and other tools bring one along, runs beside the app in front |
| Input and views | `input`, `monkey`, `uiautomator dump`, `UiAutomation`, and `ime` for a keyboard that such a helper brings to write what no key has |
| Ports | `forward` and `reverse`. As in the official emulator, an app reaches the computer as `10.0.2.2`, and a name server that runs on the computer itself as `10.0.2.3` |
| Looking | `logcat`, `dumpsys`, `screencap`, `screenrecord`, `top`, and about a hundred Unix commands |
| Settings | `settings`, `wm`, `svc power stayon`, `cmd uimode night yes` for the dark theme, `cmd clipboard`, `svc wifi disable` or `cmd connectivity airplane-mode enable` for apps without a network |
| State | `snapshot` keeps [the whole device](#snapshots) as it is, and goes back to that (on Linux) |
| On another screen | tools that bring version 4 of the server of scrcpy along, such as the device panel of T3 Code. They get up to 60 pictures a second, and send taps, keys and text. There is no sound, and clipboard text from the computer is not copied |

`screencap`, `screenrecord` and tools that show the screen leave windows black that forbid pictures (`FLAG_SECURE`), as on a phone, and `screencap` says so in `logcat`. In the window of Tinydroid and on the page of `--serve` they are there.

Every app gets a new process of Tinydroid. `adb` stays connected over that, and `adb logcat` goes on with the lines of the next app, so it can be started before the app, as `flutter run` does it. So do the ports of `forward` and `reverse`, `screenrecord`, and the picture on another screen. What else is open ends when the app changes: a shell somebody types into, what it has started with `&`, `logcat | grep` inside the device (filter on the computer instead: `adb logcat | grep`), and other connections through a forwarded port.

A helper that runs beside the app ends with it, too. If it listens at a port that somebody has called from the computer, it begins anew beside the next app, and whoever calls meanwhile waits until it is there. The same goes for one that has taken its place. So Maestro can stop one app and open another.

The home screen is drawn by one view, but for such tools each app on it is a view with its name, as in other launchers. `tapOn: "Calculator"` opens it, and a long press its menu.

After a tap into a field the [keyboard](#keyboard-and-bar-on-the-screen) comes, and the first `input keyevent BACK` closes it and does nothing else. `dumpsys input_method` says `mInputShown=true` until then. `input text` writes whether it is there or not. For tests that need the whole screen, `settings put secure show_ime_with_hard_keyboard 0` keeps it away. The rules for Back stay the same then.

Dialogs and menus fade or slide in, as on a phone. Tests are quicker without that: `settings put global window_animation_scale 0`.

There is no debugger (JDWP) yet: "Run" in Android Studio works, "Debug" does not.

The port is open to this computer only, and it does not ask for a key. The shell is that of a phone from the shop: it has no root. Only `run-as` does more than there: it opens the data of every app that is installed.

`tinydroid --console` opens the same shell without adb. `help` lists what Tinydroid adds to it.

## Options

| Option | |
|---|---|
| `--serve PORT` | show the screen as a page at `http://localhost:PORT` |
| `--app FILE` | install an APK for this run; can be given more than once. An archive (`.xapk` and so on) is installed for good |
| `--net`, `--offline` | allow the network (with `--serve` or a script, off unless given), block it (in a window, on unless given) |
| `--no-stats` | send no [statistics](privacy.md) in this run; `--no-telemetry` is the same |
| `--share FOLDER` | a folder of the computer that apps see as `/sdcard/Computer` |
| `--adb [PORT]`, `--no-adb` | let `adb` connect, on port 5555 or another one; do not |
| `--console` | a shell of the device in this terminal |
| `--fps N` | frame rate for this run |
| `--game`, `--no-game` | game mode for everything, or for nothing |
| `--gl gpu`, `cpu`, `auto` | who draws OpenGL |
| `--landscape` | hold the device lying, for apps that do not mind |
| `--tv` | a television instead of a phone: 1920x1080 unless `--size` says something else, a remote control (the arrow keys, Enter and Esc) instead of fingers, and the page that an app has for televisions |
| `--size WxH`, `--dpi N` | another screen, for example `--size 1080x1920 --dpi 480` |
| `--locale id-ID` | another language and country than that of the computer |
| `--565` | 16-bit colours, which takes less memory |
| `--budget MB` | above this, pages of files are released and unused memory is packed (50); [with 256 or more](#files-disk-and-memory) the device is quicker, 0 is no limit |
| `--no-pack` | do not pack memory |
| `--no-jit` | interpret native code instead of translating it |
| `--safe-writes` | write caches to the disk as well, and wait for the disk when an app asks for it |
| `--proxy URL` | reach the network through an HTTP proxy |
| `--sim CC` | a SIM card from this country, such as `id`, to try an app with it; otherwise there is none |
| `--name NAME` | tells this device from [others](#more-than-one-device): apps, `adb` and the title of the window or page say "Tinydroid NAME" |
| `--data FOLDER`, `--sys FOLDER` | another place for apps and data, or for the system image |
| `--script "..."` | without a window: wait, take pictures, measure, and use an app; `--help` lists the commands |
| `--log 2..7` | the least important message in the log: 2 is everything, 7 almost nothing |
| `--check [FILE]` | only on Windows: try all parts, see [below](#when-something-goes-wrong) |

`tinydroid --help` lists them all. A development build has a few more, for tests.

## Language

Tinydroid speaks the language of the computer if it knows it, and otherwise English. So far it knows English, Indonesian and Simplified Chinese; [another language is one text file](../CONTRIBUTING.md#translating). "Language and region" in Settings changes it at once, for Tinydroid and for the apps. The words of Android itself, such as Copy and Paste, are there in 80 languages. The log, the console and `--help` are always in English.

## Frame rate

The rate can be dynamic, which is about 60, or 30, 60, 90 or 120 frames per second. A frame is only drawn when something has changed. On Windows the rate goes with the monitor: 120 on a 60 Hz monitor gives 60, dynamic on a 144 Hz monitor gives 72.

Set it in Settings, behind the three dots below the picture, or through adb:

    adb shell settings put system peak_refresh_rate 120

In the console, `fps 120` sets it, and `rate 5` counts for five seconds how many frames were shown and how evenly they came.

If an app is too heavy for the chosen rate, it gets an even fraction of it, for example 60 instead of 120. Games do not: each of their frames is shown as soon as it is there.

A film of the screen (`screenrecord`, tools that show it) has what the device draws: at a rate of 30 no more than 30, and never more than 60 pictures a second.

The status bar shows how much RAM is in use. Under "Status bar" in Settings one line hides that, and another one shows the frame rate beside it.

## Keyboard and bar on the screen

A tap into a text field brings up a keyboard, and the app makes room for it as on a phone. So you can see whether a form moves up or whether something of it stays covered. The keys fit the field: letters, digits, a telephone number, a date, an address of e-mail or of a page. Hold the key that deletes, and it goes on. Tap shift twice, and the capitals stay. Hold a letter or a sign, and others of its kind come up above it, such as é, ñ or ¿: slide to the one you want and let go. When the device speaks Spanish, ñ has a key of its own. The keyboard of the computer types into the same field, and it is the one for other scripts. The one on the screen has Latin letters only, and it suggests no words.

Back closes the keyboard first, and only the next Back is for the app.

The bar at the bottom is one of three, and Settings has the choice under "Bar at the bottom":

| Choice | `navigation_mode` | What it does |
|---|---|---|
| Swipes | 2 | A thin bar, 16 dp high. Swipe up from it to go to the home screen, and in from the left or right edge to go back. An arrow shows how far you are; swipe back out to stay. |
| Buttons | 0 | A bar 48 dp high with Back and Home. There is no button for open apps, because only one app runs at a time. The bar stays at the bottom when the device lies on its side. |
| No bar | -1 | Apps have the whole height. |

Apps are told which one is there, as on Android 11. They get its height as insets (`WindowInsets`, `react-native-safe-area-context`, `SafeAreaView`), and hear of it at once when you choose another one. An app that keeps a part of an edge for itself (`setSystemGestureExclusionRects`) gets the swipes there. In game mode neither of the two bars is shown, and there are no swipes for Back and Home.

If the page of an app goes on behind the buttons, something translucent lies between them: light or dark, as the app says its page is. The library for splash screens (`androidx.core.splashscreen`) turns this off on Android 10 and 11, but not on newer ones. Tinydroid shows what people see on the newer ones. An app whose own theme has `android:enforceNavigationBarContrast` set to `false` has nothing there.

With `adb`:

    adb shell settings put secure navigation_mode 0                 # buttons; 2: swipes, -1: no bar
    adb shell settings put secure show_ime_with_hard_keyboard 0     # no keyboard on the screen; 1: with it

The second one is the line "Keyboard on the screen" under "Device" in Settings.

A television (`--tv`) has neither.

## A hole or a notch in the screen

Most phones have a camera where the status bar is. Settings has the choice under "Cut out of the screen", to see what an app does there:

| Choice | `display_cutout` | What is there |
|---|---|---|
| Nothing | none | The whole screen, as it comes. The status bar is 24 dp high. |
| Hole | hole | A round hole in the middle of the status bar, which is 40 dp high. |
| Notch | notch | A notch 96 dp wide. The status bar is 48 dp high. |

    adb shell settings put secure display_cutout notch

When the device lies on its side, so does the camera: it is at the left or at the right, and the status bar has its 24 dp again.

Apps are told as on Android 11. They get the place of it (`DisplayCutout`) and the height of the status bar as insets, and hear of it at once when you choose another one. An app that hides the status bar or lies on its side gets only the screen beside it and stays black there, unless it says that it can deal with it (`windowLayoutInDisplayCutoutMode`). Pictures and films of the screen show the hole or the notch in black, so that you see what it hides.

What has no room beside it in the status bar is left out, such as the RAM of web pages.

## Photos

There is no camera. But an app that leaves a photo to the camera app (`MediaStore.ACTION_IMAGE_CAPTURE`) gets one: a page opens with a test picture that has the date and the time in it, so that no two photos are the same. "Choose a picture" takes one from the device instead, for all apps, until you tap "Test picture".

What needs a camera of its own stays without one: a preview inside the app, a scanner for QR codes, and video. An app that first asks whether the device has a camera is told that it has none.

## Rotation, full screen and keys

The device turns when an app asks for it. Rotation and full screen are remembered for each app.

| Key | |
|---|---|
| F11, Alt+Enter | full screen; the buttons appear when the mouse touches the lower edge |
| Ctrl+R | turn the device |
| F10 | show the frame rate |
| Ctrl+V | paste text |
| Ctrl+Shift+F9 | what the keys do in this game (see below) |
| Esc, right mouse button | Back; closes the keyboard on the screen first |
| Arrows, Enter | on the home screen: go to an app and open it; hold Enter for its menu |
| Wheel | scroll |

The keyboard of the computer types into the text field that has the focus. If there is none, apps get the keys themselves, which games use (arrows, WASD, Space, Enter).

**Gamepad.** On Windows, use an XInput controller in the native window, for example an Xbox controller. In a browser, click the screen and press and release a button on a standard controller. Open the game, let go of the controls and press Ctrl+Shift+F9. Press a button instead of a key. A○ is the bottom face button. For a stick, move the left stick or press the directional pad, let go, click "Stick" and choose its center. The stick acts as four directions, including pairs for diagonals. One controller works at a time. The app gets the touches or keys you chose. After leaving the window or connecting a controller, release all buttons and triggers and center the stick before playing again. On Windows it can take a few seconds to find a new controller.

**Keys for games that are made for fingers.** Open the game and press Ctrl+Shift+F9. A layer opens above it. Press a key, then click the place that it is to touch, or drag for a swipe. "Stick" makes a stick out of W, A, S and D or four other keys, and "Another key" makes one key into another, for example J into Enter. A click on a circle deletes it. "Done" or Ctrl+Shift+F9 closes the layer, and from then on the keys work whenever this app is open. A finger stays down as long as its key does, and several keys are several fingers. While a text field has the focus every key is what it is, and Esc is always the back button. Settings → "Keys for games" lists the apps that have such keys. There you can switch them off, copy them to another app and delete them. A place is a part of the width and height of the screen, so copied keys fit an app that has its buttons at the same places and is held the same way. In a browser the keys for this are letters, digits, the arrows, Space, Enter, Tab, Backspace, Delete, Home, End, Shift and the left Ctrl. Ctrl together with another key belongs to the browser there: Ctrl+W closes the tab. One press is one touch: there is no turbo, no repeating and no recording, because that would be an auto clicker, and Tinydroid does not help bots.

## Game mode and graphics

Game mode removes the limit on memory, packs nothing, uses all cores for drawing and keeps 60 frames per second. It turns itself on for apps that declare themselves as games, that use a known engine (Unity, Cocos, Godot, libGDX, SDL and others) or that draw the whole screen with OpenGL, and it ends with the game. Settings, `--game` and `--no-game`, or `game on|off|auto` in the console override it.

In game mode OpenGL is drawn by the graphics card, if its driver supports OpenGL 4.3 or OpenGL ES 3. Everything else uses a renderer of our own on the processor, because loading a driver can take hundreds of megabytes. Settings, `--gl`, or `gl gpu|cpu|auto` in the console override that. If a driver takes Tinydroid down, the next start uses the processor.

From its second start on, a game that the graphics card draws has as many pixels as its window shows, up to 1920x1080. If the card cannot keep up with that for half a minute, the game gets fewer the next time.

The graphics card has been tested with Mesa's software drivers, and little with real cards. If the window of a game stays black or flickers, turn off "Straight to the window" in Settings. If the picture is wrong, let the processor draw. A report with the name of the card helps.

## Web pages in apps

Tinydroid has no web engine of its own. A WebView is drawn by the Chrome or Chromium of this computer, which runs without a window, with a folder of its own in `storage`, and only while a page can be seen. It takes about 240 MB then, which are not part of Tinydroid's own memory; the title of the window shows them separately. Without a browser an app gets a button that opens the page outside. `TINYDROID_BROWSER` can name the program if it is not found.

An app can also open a page in the browser that you use yourself, to sign in for example, and get the answer back through an address of its own (`org.example.app:/callback`). For that, Tinydroid registers the name with the system for the current user, for 15 minutes at most: under `HKCU\Software\Classes` on Windows, as a `.desktop` file on Linux. It does so only if no other program has that name, and takes it back when the answer is there.

## Files, disk and memory

The shared storage of the device is `storage/storage/emulated/0`. The app Files shows it, and on Windows it can open a folder in Explorer.

Caches of apps stay in memory and are not written to the disk. Everything else is written, but not at once: a crash of an app or of Tinydroid loses nothing, a power failure can lose the last seconds and may damage a database that was just being written. `--safe-writes`, or the switch in Settings, writes as a phone does. Settings also shows how much has been written since the start.

An app that needs more than its budget of memory gets it. It is only asked to give back caches, as on a phone that is short of memory.

On a computer with memory to spare a device can be quicker. With `--budget 256` or more, or 0 for no limit, native code is translated sooner and more of it is kept, nothing is packed or released until the budget is nearly used up, and apps see a phone with 4 GB. A large app made with React Native opened in 2.4 instead of 3.5 seconds, with 5 instead of 8 seconds of work for the processor, and took 158 instead of 125 MB at its highest moment.

## Snapshots

On Linux the whole device can go back to how it was, with its apps, accounts, settings and files:

    adb shell snapshot save signed-in      # keep how it is now, under this name
    adb shell snapshot load signed-in      # go back to that
    adb shell snapshot list
    adb shell snapshot delete signed-in

- The app in front is put away first, as with the Home key, so it can still write down what it has only in memory. Then the home screen is there. `adb` and the page stay connected. What stands behind `save` or `load` in the same `adb shell "..."` is not done any more.
- `load` deletes what has come since then and is not in another snapshot. The device behaves as if you had just switched it on. If something goes wrong, for example because the disk is full, it stays as it was.
- A snapshot has no caches of apps in it. The number by which apps tell this device from others (`ANDROID_ID`) and your choice about statistics are not in it either: they stay with the device.
- It is a copy. It takes as much room as the apps and their data, and a few seconds for some hundred megabytes, in which the device does nothing else. Whoever can read it can read what you have signed in to.
- Snapshots lie in `storage/snapshots`. Devices can share this folder, by a link or by a mount in their containers, and one of them can load what another one has saved. That is how to copy a device.
- A folder from elsewhere that is mounted among the files of the device cannot be a part of a snapshot. Tinydroid says so and does nothing.

## More than one device

Each device needs a folder for its data and, if they are used in that way, ports of its own:

    ./tinydroid --serve 8080 --adb 5555 --net --data one --name One
    ./tinydroid --serve 8081 --adb 5557 --net --data two --name Two

- To begin the second one as a copy of the first one, use a [snapshot](#snapshots).
- With `--name` you can tell them apart. Apps, `adb devices -l`, tools that list devices and the title of the window or page say "Tinydroid One" and "Tinydroid Two".
- On Linux a folder has one device at a time, also when containers share it. A second start with the same one says which process has it, and ends with code 3.
- A device runs in a container or a virtual machine like anywhere else. Its ports are open to that container or machine only, so in Docker they need `--network host`.
- On Windows a computer still runs one device. A second start brings the open window to the front and hands it the APK or address that you wanted to open. If another version is open, it asks whether to close that one.
- In a browser a second tab waits until the first one is closed.

## What Tinydroid does not do, and why

These limits are part of the source code as well. [CONTRIBUTING.md](../CONTRIBUTING.md#what-is-not-accepted) says what that means for changes.

**No Google services.** Google Play Services and the Play Store belong to Google and are not included. Nothing pretends to be them either: an app that asks hears that the package is not there, as on every phone without Google. Many apps get along with that. Those that need Google to sign in, to receive push messages, for maps or for purchases do not, or only partly. Apps that Google Play has protected against changes (`libpairipcore.so`) do not start, and Tinydroid says so. A link to the Play Store shows a page that says so and offers F-Droid or your browser.

**No root.** The shell has the rights that the shell of a phone has, and `run-as` for every app.

**No disguise.** The device says that it is Tinydroid, also with a `--name` behind that. It does not take the name of another phone, does not claim that a store has installed an app, and reports no check as passed that it has not made. Apps that insist on a certified phone, as many banking apps and some games do, refuse to run. That is their decision, and we do not work around it.

## When something goes wrong

The log is `storage\tinydroid.log` on Windows; on Linux it is printed. It can contain names of apps and addresses of web pages, so read it before you pass it on.

On Linux a device that stands still for half a minute starts again by itself, with the app that was open. An app that had not even run for half a minute gives way to the home screen. What apps have written is there, what they had only in memory is not. `adb` and the page connect again, but rules of `adb reverse` are gone. The log then has a line `no turn of the device for 30 seconds, at` and the place in the program below it: please add these lines to the report.

On Windows, `Check.cmd` (or `--check`) tries all parts of Tinydroid on this computer in about two minutes, with a data folder that is deleted afterwards. It needs `tinydroid-v<version>-check.zip` from [Releases](https://github.com/zhinea/tinydroid/releases), unpacked into the folder of the program. The result is in `storage\check.txt` and contains no personal data.

If an app stops by itself, try it once with `--no-jit` and once with `--no-pack`. If one of the two helps, please say so in the report.

## Measurements

The numbers are megabytes of RAM for the whole process: Android, the runtime and the app together, without any limit set from outside (RSS, on Linux x86-64).

| | |
|---|---|
| Home screen | 5 to 6 MB |
| 84 open-source apps from F-Droid in use, without a network, third start | 25 MB on average |
| The same apps, the highest moment of each | 42 MB on average; 16 of them go above 50 MB for a moment, mostly games and Flutter apps |

One app beside Android Studio's emulator: [Markor](https://f-droid.org/packages/net.gsantner.markor/) from F-Droid, freshly installed, its first page open, nobody touches it for 45 seconds. Both devices have Android 11.

| | Memory | Home screen only | System on the disk |
|---|---|---|---|
| Emulator, image `google_apis` | 2,962 MB | 2,897 MB | 3,284 MB |
| Emulator, image `aosp_atd` (without Google) | 2,506 MB | 2,489 MB | 3,195 MB |
| Tinydroid | 6 MB | 5 to 6 MB | 120 MB, with the program |

The emulator ran on Linux with KVM and without a window, as a Pixel with 1.5 GB. Its number counts shared pages once (PSS).

An app that is being used takes more than one that waits: compare 25 MB from the first table with 6 MB from the second. Native code, photos and videos are what makes the difference.

To measure yourself, build Tinydroid and run `python3 tests/perf/memory.py`, or `tools/limit.sh`, which sets a hard limit that also counts the pages of files.

## Limitations

- One app at a time. Nothing goes on in the background: jobs and alarms run while their app is open. So does what it notifies about: a dot beside the clock says that there is something, and pulling at the status bar shows it. Of the tools that drive an app from an app of their own, only those work whose [helper runs beside it](#developing-with-adb).
- Games with an anti-cheat that checks what they run on are not supported.
- An app has one process. A service that its manifest puts into a second one is not started; if the app binds to it, it runs in the same process. Only an app that wants several services of a kind at once, as Firefox does for its pages, gets something like a process for each.
- Wallpapers that apps bring along are not used, and keyboards only by [tests](#developing-with-adb). Nobody sees those. The keyboard on the screen is always that of Tinydroid.
- Programs in a terminal app: Ctrl-Z does nothing, and what is left running in the background ends with the app.
- Native code only for arm64-v8a.
- No camera, except for [photos that an app leaves to the camera app](#photos). No microphone, location, sensors, Bluetooth, NFC, USB or telephone, and no app can record the screen.
- Video: H.264 and H.265 with 8 bits. VP9, AV1 and others only if the app brings a decoder. Of a WebM or MKV file with such a video, the built-in player plays only the sound.
- Sound: AAC, MP3, Ogg Vorbis, Opus, FLAC and WAV. HE-AAC plays without its high frequencies. xHE-AAC needs Windows 11 22H2 or later; elsewhere it is silent, and a video with it plays.
- Without a graphics card OpenGL ES 1.1 to 3.0 is drawn by the processor. That is fine for 2D games and too slow for heavy 3D games.
- Chinese, Japanese, Arabic, Hindi and other scripts are drawn with the fonts of the computer. Where it has none for a script, boxes stand in for the letters.
- No debugger.
- What an app prints becomes a PDF file in the folder with the downloads.
- In the browser: no network, no web pages in apps, and everything is interpreted.

[roadmap.md](roadmap.md) says which of these are being worked on, and where help is welcome.

## Patents

Tinydroid contains decoders for H.264, H.265 and AAC. In some countries patents of others may cover these standards. The license grants rights only to patents of the contributors. Whoever distributes or sells Tinydroid has to find out for themselves whether a licence is needed.
