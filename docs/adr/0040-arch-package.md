# 0040 — Install on Arch Linux as a pacman package

Status: proposed · 2026-12-28 · T54 (#157)

- **Context:** T54 needs an installer for Arch Linux with a desktop entry and an icon; the format
  was not decided.
- **Decision:** a `PKGBUILD` in `packaging/arch/` builds a pacman package from the checkout;
  `makepkg -si` installs it and `pacman -R overkilled-whiteboard` removes every file it installed.
  The package holds the `wb` binary, `overkilled-whiteboard.desktop`, a 512×512 PNG icon and the
  licence. The window's app id equals the desktop entry's name, so the desktop shows its icon.
  Publishing to the AUR is left to a later decision.
- **Why:** pacman tracks the files, so uninstalling needs no script of ours; the same `PKGBUILD`
  can go to the AUR unchanged except for its `source`.
- **Consequences:** `makepkg`'s LTO is off (`options=(!lto)`), because `ring` does not link with
  C LTO flags. When T53 moves the binary to the launcher crate, the `PKGBUILD`'s `-p wb-app` changes
  with it.
