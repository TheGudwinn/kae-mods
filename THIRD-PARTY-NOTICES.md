# Third-party notices

This project is licensed under the PolyForm Strict License 1.0.0 (see [LICENSE](LICENSE)). It builds on the
following third-party work, which stays under its own terms.

## ValveResourceFormat

- **Upstream:** [ValveResourceFormat](https://github.com/ValveResourceFormat/ValveResourceFormat), MIT License
- **Scope:** the file layouts read by [src-tauri/kae-source2/](src-tauri/kae-source2/), see
  [NOTICE-ValveResourceFormat.txt](src-tauri/kae-source2/NOTICE-ValveResourceFormat.txt)

## UnRAR

RAR archives are opened with the UnRAR source code by Alexander Roshal, through the
[unrar](https://crates.io/crates/unrar) crate. Its licence asks for this paragraph:

> UnRAR source code may be used in any software to handle RAR archives without limitations free of charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR compression algorithm, which is proprietary. Distribution of modified UnRAR source code in separate form or as a part of other software is permitted, provided that full text of this paragraph, starting from "UnRAR source code" words, is included in license, or in documentation if license is not available, and in source code comments of resulting package.

## Earlier versions

Earlier versions contained code and data of
[Deadlock Mod Manager](https://github.com/deadlock-mod-manager/deadlock-mod-manager) (GPL-3.0):

- **Up to 0.3.1:** the 3D viewer, the model reader and the graphics presets. These versions are under GPL-3.0.
- **0.4.0:** most of it was replaced on 2026-12-24, but parts of the 3D viewer and the model reader remained: the list of
  hero movements, the choice of colour textures, the standing pose, and values for lights, outline and living materials.
  Those parts stay under GPL-3.0.
- **0.4.1:** the remaining parts were written anew on 2026-12-25.
