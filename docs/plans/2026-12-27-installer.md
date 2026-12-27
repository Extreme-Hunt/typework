# Windows installer

Modelled on Lodestone (`packaging\windows`), at the user's request on 2026-12-27.

- An MSI made with WiX 5.0.2, for the current user only: program, Start menu entry, licences. Removing it keeps the texts.
- `package.ps1` builds without the name of the Windows account in the program, and stops if it is there.
- `test-installer.ps1` installs, updates and removes it for real under another name.
- Not included: updating itself, signing and releases (Typework isn't on GitHub), Linux and macOS.
