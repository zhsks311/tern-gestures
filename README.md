# Mouse gestures for Tern

English | [한국어](README.ko.md)

**Switch, open and close [Tern](https://stencil.so/tern) tabs by drawing with the right mouse button.**

- **Nothing to memorize.** Hold the right button, draw, let go. A label shows what will happen.
- **Your right-click still works.** A click that doesn't move is passed on to Tern.
- **Any stroke, any command.** Map a stroke to anything in Tern's command palette.
- **Made for long chats.** Jump between the messages you sent to [omp](https://omp.sh).
- **One stroke, one message.** Send omp a message you often type, such as "Commit and push".

<img src="demo.gif" width="800" alt="With the right mouse button held, a stroke to the right switches to the next tab, and each stroke up jumps to an earlier message sent to omp">

## Gestures

| Draw | Action |
| :---: | --- |
| ← | Previous tab |
| → | Next tab |
| → ↑ | New tab |
| ↓ → | Close tab |
| ← ↑ | Reopen closed tab |
| ↑ | Jump to the last message you sent. Again: the one before it |
| ↓ | Come back down one message at a time, then to the bottom |
| ↑ ↓ ↑ | Scroll to top |
| ↓ ↑ ↓ | Scroll to bottom |

In a shell, ↑ and ↓ jump between the commands you ran.

Changed your mind? Keep drawing until the label says "no action", then let go.

## Install

You need Windows (x64) or macOS, and [Git](https://git-scm.com).

1. Run this in Tern, or paste the address into **Plugins › Install…** in Tern's settings:

   ```sh
   tern plugin install github.com/zhsks311/tern-gestures
   ```

   The plugin then downloads its helper program, which is smaller than 1 MB.

2. **macOS only:** when macOS asks, allow Tern under **System Settings › Privacy & Security › Accessibility**. Strokes do nothing until you do.

3. Try it. Open a second tab, hold the right button over the terminal, draw to the left and let go. Tern switches to the previous tab.

Tested with Tern 1.0.4 on Windows 11 and on an Apple silicon Mac. The macOS helper is also built for Intel Macs, but has not been tested on one.

## Change the gestures and the line color

Open Tern's command palette (Ctrl+Shift+P, or ⌘K on a Mac) and run **Change mouse gestures**. Here a new stroke, → ↓, gets the command **Split right**:

<img src="demo-edit.gif" width="800" alt="Change mouse gestures opens from the command palette. Add a gesture is picked, a stroke right and then down is drawn, Split right is chosen, and drawing the stroke again splits the window">

- **To change a gesture,** pick it, then pick a command. Pick "no action" to turn the gesture off.
- **To add a gesture,** pick **Add a gesture…**, draw up, down, left and right in any order, then pick a command. Diagonals and free shapes don't count.
- **To send omp a message you often type,** pick **Send a message to omp…** instead of a command and type it, such as "Commit and push". It is sent only when the chat's input box is empty.
- **To delete a gesture you added,** pick it, then pick **Delete this gesture**.
- **To change the line color,** pick **Line color…**, then a color or your own color code.

You can use every command the palette lists, including those of other plugins. Your changes stay when you update or reinstall.

Here ↓ ← sends "Commit and push". This works in omp chats, not in a shell:

<img src="demo-message.gif" width="800" alt="A stroke down and then left is added, Send a message to omp is picked and Commit and push is typed. Drawing the stroke again sends that message to omp">

## Update

The plugin looks for a new version once a day and tells you when there is one. To install it, open Tern's command palette (Ctrl+Shift+P, or ⌘K on a Mac) and run **Update mouse gestures**. Your gestures and line color are kept.

<details>
<summary>Updating from 0.1.0, or using a helper you built yourself</summary>

In these two cases the helper runs from inside the plugin's folder, and Windows does not let Tern replace a folder while a program runs from it. On Windows, stop the helper first (PowerShell):

```powershell
Get-Process gesture | Where-Object Path -Like "$(tern plugin dir)*" | Stop-Process
```

Then install again. This replaces `gestures.luau`. If you changed that file in 0.1.0, make the same changes in the command palette afterwards.

```sh
tern plugin install github.com/zhsks311/tern-gestures --force
```

</details>

## Remove

```sh
tern plugin remove gestures
```

Tern keeps the plugin's data folder, which holds the helper program. To delete that too, remove `%LOCALAPPDATA%\Tern\plugin-data\gestures` on Windows or `~/Library/Application Support/Tern/plugin-data/gestures` on a Mac.

## What it runs, contacts and writes

Tern does not report mouse drags over a terminal to plugins. So this plugin starts a small helper program built from [gesture.rs](gesture.rs).

- **Runs:** one helper per Tern window, which ends when the window closes or the plugin is turned off. `tern ctl`, when you jump between messages, to find the message on screen and scroll to it. `tern plugin install`, only when you run the update.
- **Watches:** the mouse, never the keyboard. On Windows it hooks the mouse only while Tern is in front or the pointer is over it. On macOS it receives only right-button events.
- **Contacts:** GitHub only. It downloads the helper from [this repository's release](https://github.com/zhsks311/tern-gestures/releases/tag/v0.1.0) once, and reads the version number in this repository once a day.
- **Checks:** the helper runs only if its SHA-256 matches the one written in [helper.luau](helper.luau).
- **Writes:** the helper and two small files, your settings and the last scroll, in the plugin's data folder.

## Build the helper yourself

You need [Rust](https://rustup.rs), and the Xcode command line tools on macOS. The plugin uses your build instead of the downloaded one until the next update.

- Windows (PowerShell): `& "$(tern plugin dir)\gestures\build.cmd"`
- macOS: `sh "$(tern plugin dir)/gestures/build.sh"`

## License

[MIT](LICENSE). The helper program includes the libraries listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
