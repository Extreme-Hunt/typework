# Lessons

- Start with the simplest version of a design. Eight fuller designs were rejected before three small windows with only the
  essentials led to a choice.
- The app is for general use. Nothing in it refers to a game.
- A window that comes to the front loses the first letters, because the text box in it doesn't have the focus yet. Wait a
  moment after a click or a change of window.
- Give a test script the absolute path of the program. Windows doesn't start `target/release/...` from Python.
- egui doesn't draw a minimized window, so nothing that protects the user may depend on drawing. A key that was being chosen
  blocked the whole keyboard that way.
- Windows refuses F12 in `RegisterHotKey`. Renew the keyboard hook every few seconds instead.
- A window that grows has to stay above the taskbar. Check its place on the screen, not only its picture.
- Two buttons in the same place both get a click of a double click.
- Before stopping a test with real input, check whether it has begun. Its windows stay behind.
- The window in front isn't always one that someone chose. Minimizing a window brings the next one to the front.
- Windows can shut down without `on_exit`, and a minimized window only gets `logic`, not `ui`. Save there.
- What a run uses and what is saved have to be the same, so both come from `App::whole`.
- A second review by someone who hasn't seen the first finds more than reading your own code again.
- Try a safety rule on every ordinary way to do the task. "Only a clicked window" also blocked the taskbar and quick taps.
- Nothing may move under the pointer after a click, because the second click of a double click then hits something else.
- egui doesn't scroll to a control that gets the keyboard focus.
- A usual Rust build contains the name of the Windows account. Share only what `packaging\windows\package.ps1` makes.
- Windows PowerShell started from PowerShell 7 misses standard commands, unless `PSModulePath` is cleared first.
