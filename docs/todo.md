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

Built on 2026-12-27. 32 automated tests, and 16 checks with real windows, keys and clicks (`tests/real/test.py`). Those
found that letters were lost just after a click back to the window, which is fixed. Not tried with real use: a window
that runs as administrator, and dragging a text (only in an automated test).
