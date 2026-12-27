# Typework

Types your texts for you on Windows, in turn. Write a few texts, choose how often, press Start and click where the
text should go. F12 starts and stops it from any window, except one that runs as administrator.

- One list of texts: add, change, remove, and drag them into another order.
- A pause in seconds between two texts, with or without Enter after each.
- More options: random order, stop after a number of texts, letters per second, the countdown (0 is off) and the start
  and stop key.
- It types only in the window that you chose. It pauses while another window is in front, or while you hold Ctrl, Alt,
  Shift or the Windows key.
- Hebrew and Arabic are typed correctly, but the words of a sentence look out of order in Typework itself.
- It can't type in a program that runs as administrator, because Windows doesn't allow that.

Everything is saved in `%APPDATA%\Typework\settings.json`, as plain text, so don't put a password in it. The log beside it has
errors and when runs start and stop, but never your texts.

Share only the installer. The program of a usual build contains the name of your Windows account.

## Development

| | |
|---|---|
| Build | `cargo build --release` makes `target\release\typework.exe` |
| Installer | `powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1` makes `dist\typework-<version>-windows-x64.msi`; the top of the script says what it needs |
| Test the installer | `powershell -ExecutionPolicy Bypass -File packaging\windows\test-installer.ps1` |
| Test | `cargo test` |
| Pictures of the window | `cargo run --example pictures -- <folder>`, as raw RGBA after the width and height |
| Test with real keys and clicks | `python tests/real/test.py target/release/typework.exe`, which waits until nobody uses the PC |

`TYPEWORK_DIR` chooses another folder for the settings. The font is Nunito, under the SIL Open Font License
(`assets/OFL.txt`).
