# To do

Plan: [Typework](plans/2026-12-27-typework.md), approved 2026-12-27 with a key and a countdown that can be changed.

- [x] Choose a design: K, Simple list
- [x] Approve the plan
- [x] Project, model and storage
- [x] The run
- [x] Windows part
- [x] The window
- [x] Icon and release build
- [x] Real test

## Review

Built on 2026-12-27 and reviewed three times against `D:\projects\code-concerns`; the findings are fixed. 54 automated
tests, and 24 checks with real windows, keys and clicks (`tests/real/test.py`).

Not tried by hand: a window or a copy that runs as administrator, the lock screen, shutting down Windows, a touchpad or
touch screen, the taskbar, dragging a text with a real mouse, several screens and a screen reader.

## Installer

`dist\typework-0.1.0-windows-x64.msi`, built on 2026-12-27 ([plan](plans/2026-12-27-installer.md)). All 14 checks of
`packaging\windows\test-installer.ps1` pass. Not tried by hand: clicking through its pages, and another PC.

Open: Typework has no licence of its own yet.
