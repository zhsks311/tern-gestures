# Mouse gestures for Tern

Hold the right mouse button, draw a short stroke, and let go: the [Tern](https://stencil.so/tern) terminal switches, opens or closes tabs. A plain right-click keeps working as before.

<img src="screenshot.png" width="340" alt="A stroke drawn down and then right in Tern, with a label below it that says Close tab">

| Draw | Action |
| --- | --- |
| ← | Previous tab |
| → | Next tab |
| → ↑ | New tab |
| ↓ → | Close tab |
| ← ↑ | Reopen closed tab |
| ↑ | Scroll to top |
| ↓ | Scroll to bottom |

To drop a stroke, keep drawing until the label says "no action", then let go. Whether Tern asks before it closes a tab is set under **Sessions › Closing** in Tern's settings.

한국어 설명은 [아래](#한국어)에 있습니다.

## Install

Works on Windows (x64) and macOS. Tested with Tern 1.0.4 on Windows 11 and on an Apple silicon Mac. The macOS program is also built for Intel Macs, but has not been tested on one. You need [Git](https://git-scm.com), which Tern uses to download the plugin.

1. Install the plugin:

   ```sh
   tern plugin install github.com/zhsks311/tern-gestures
   ```

   Tern now says "Plugin Mouse Gestures failed to load", because the helper program is not there yet. The next step adds it.

2. Download the helper program into the plugin's folder. Tern notices the new file and starts the plugin by itself.

   Windows (PowerShell):

   ```powershell
   Invoke-WebRequest https://github.com/zhsks311/tern-gestures/releases/latest/download/gesture.exe -OutFile "$(tern plugin dir)\gestures\gesture.exe"
   ```

   macOS:

   ```sh
   cd "$(tern plugin dir)/gestures" && curl -fLO https://github.com/zhsks311/tern-gestures/releases/latest/download/gesture && chmod +x gesture
   ```

3. macOS only: when macOS asks, allow Tern under **System Settings › Privacy & Security › Accessibility**. Until you do, strokes do nothing. You don't need to restart Tern afterwards.

4. Open a second tab, hold the right button over the terminal and draw to the left. A line follows the pointer, a label names the action, and Tern switches to the previous tab when you let go.

Step 1 also works from Tern's settings: paste `github.com/zhsks311/tern-gestures` into **Plugins › Install…**.

## Change the gestures

Open the list of gestures in Tern:

```sh
tern open "$(tern plugin dir)/gestures/gestures.luau"
```

Each line maps a stroke to a Tern command. Write the directions in the order you draw them: `L` left, `R` right, `U` up, `D` down. For example, add this line inside the braces to split the terminal with → ↓:

```lua
RD = "split_right",
```

Save the file. The new stroke works at once, and its label says "Split right". `tern docs reference/actions` lists the commands you can use.

## Update or remove

An update replaces the plugin's whole folder. If you changed `gestures.luau`, copy it somewhere else first and put it back afterwards.

1. Windows only: stop the helper program, because Windows does not let Tern replace or delete the folder while the helper runs from it. Tern then says "Mouse gestures stopped".

   ```powershell
   Get-Process gesture | Where-Object Path -Like "$(tern plugin dir)*" | Stop-Process
   ```

2. To update, install again with `--force`, then repeat step 2 of [Install](#install):

   ```sh
   tern plugin install github.com/zhsks311/tern-gestures --force
   ```

   To remove the plugin instead:

   ```sh
   tern plugin remove gestures
   ```

## Build the helper program yourself

You need [Rust](https://rustup.rs), and the Xcode command line tools on macOS. Do this instead of step 2 of [Install](#install).

- Windows (PowerShell): `& "$(tern plugin dir)\gestures\build.cmd"`
- macOS: `sh "$(tern plugin dir)/gestures/build.sh"`

## What it runs, contacts and writes

Tern does not report mouse drags over a terminal to plugins. So this plugin starts a small helper program, `gesture`, built from [gesture.rs](gesture.rs).

- **Runs:** one helper per Tern window. It ends when the window closes or the plugin is turned off.
- **Watches:** the mouse only, never the keyboard. On Windows it hooks the mouse only while Tern is in front or the pointer is over it. On macOS it receives only right-button events, and that needs the Accessibility permission.
- **Passes on:** a right-click that moves less than 16 px goes to Tern as usual.
- **Contacts and writes:** no servers, no files.

## License

[MIT](LICENSE). The helper program includes the libraries listed in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

## 한국어

오른쪽 버튼을 누른 채 짧게 그으면 Tern의 탭을 옮기고, 열고, 닫는 플러그인입니다. 움직이지 않은 오른쪽 클릭은 그대로 작동합니다. 그을 수 있는 방향과 동작은 맨 위 표에 있습니다. 긋다가 그만두려면 안내가 "동작 없음"으로 바뀔 때까지 더 긋고 놓습니다.

1. `tern plugin install github.com/zhsks311/tern-gestures`로 설치합니다. Git이 있어야 합니다. 플러그인을 불러오지 못했다는 알림이 뜨는데, 보조 프로그램이 아직 없어서 그렇습니다.
2. 위 [Install](#install)의 2번 명령으로 보조 프로그램을 내려받습니다.
3. 맥에서는 시스템 설정 › 개인정보 보호 및 보안 › 손쉬운 사용에서 Tern을 허용합니다. 허용하기 전에는 그어도 아무 일이 없습니다.
4. 탭을 두 개 열고, 터미널 위에서 오른쪽 버튼을 누른 채 왼쪽으로 긋습니다. 이전 탭으로 가면 설치가 끝난 것입니다.

동작은 플러그인 폴더의 `gestures.luau`에서 바꿉니다. 여는 명령과 예시는 [Change the gestures](#change-the-gestures)에 있습니다.

업데이트와 삭제는 [Update or remove](#update-or-remove)의 순서대로 합니다. 윈도우에서는 보조 프로그램을 먼저 멈춰야 합니다. 업데이트하면 바꿔 둔 `gestures.luau`가 원래대로 돌아가므로 먼저 복사해 둡니다.

보조 프로그램은 마우스만 보고, 서버에 접속하거나 파일을 쓰지 않습니다.
