# Bundled fonts

1. Inputs
   - Text: every key and string value in the five-locale `app/assets/i18n/*.json`; every key and string value in every other `app/assets/*.json`; every non-ASCII character in `A:\code\BanaPE-gpui\core\src\**\*.rs` and `A:\code\BanaPE-gpui\core\patches\**\*.toml`, including tests and comments; printable ASCII (`0x20`–`0x7E`) and the marks listed in `EXTRA_CHARS` in `scripts/subset_fonts.py`. Over-inclusion is deliberate (section 6).
   - Source faces: `C:/Windows/Fonts/NotoSerifSC-VF.ttf`, `C:/Windows/Fonts/NotoSansSC-VF.ttf`, `A:/tmp/fonts-dl/NotoSerifKR-VF.ttf`, `A:/tmp/fonts-dl/NotoSansKR-VF.ttf`. Override on the command line in the order serif, sans, serif KR, sans KR.
   - Tool: `fonttools==4.69.1`, the version pinned as `FONTTOOLS_VERSION` in `scripts/gate.py`. Any other fonttools version rewrites every output file.

2. Commands (this order, after the copy is final)
   - `python scripts/subset_fonts.py` — writes the four variable subsets `app/assets/fonts/BanaPE-Noto{Serif,Sans}{SC,KR}-VF.ttf`.
   - `python scripts/static_weights.py` — reads those four files and writes the twelve static instances `app/assets/fonts/static/BanaPE-<family>-<500|600|700>.ttf`.
   - `cargo build --offline --locked --workspace` — `include_bytes!` in `app/src/main.rs` bakes the bytes into the binary, so an old binary keeps the old subset.

3. Output
   - Variable subsets: byte-identical for the same text, source faces and fonttools version. `scripts/gate.py` (`check_font_subset`, pre-push) re-cuts them into `A:\tmp\banape-gpui-target\font-subset\` and compares sha256.
   - Static instances: identical in every table except `head`, where fontTools stamps `head.modified` with the save time (that table's 8 bytes) and `checkSumAdjustment` follows from the file checksum. They are not sha-checked; `check_fonts` and `check_glyphs` cover weight naming and glyph coverage across the union of all bundled cmaps.
   - The four VF files carry the source face's `head.modified` (subsetting does not stamp the run time); only the statics carry the cut time.

4. Re-cut of 2027-01-01
   - Commit `8fcd568` re-cut all 16 files from `app/assets` with `fonttools 4.69.1`; files were written between `15:01:07` and `15:01:31` and committed at `15:06:47`.
   - The charset grew by 12 characters — `也`, `仍`, `何`, `弃`, `撤`, `権`, `此`, `状`, `由`, `销`, `권`, `청` — taken from `app/assets/i18n/zh-CN.json`, `app/assets/i18n/ja.json`, `app/assets/i18n/ko.json` and the engine strings `src/engine/handback.rs`, `src/patches/context.rs`. Charset size: `1331` characters.
   - Size change: `+3.5`–`+5.8` KB per variable font, `+2.1`–`+3.4` KB per static; glyphs `+10` on the SC subsets, `+8` on the KR subsets. The growth is the new outlines in `glyf`, plus 40 bytes each in `loca`, `cmap` and `hmtx` (glyph count × 4).

5. Re-cut of 2027-01-01 19:34 (working tree)
   - `python scripts/subset_fonts.py` (19:34:44–19:34:51) then `python scripts/static_weights.py` (19:34:51–19:35:12), both with `fonttools 4.69.1`, charset `1379` characters.
   - The cmap union gained 36 non-ASCII characters over the previous 16:12 cut: `之二们但值冒半却另同四填少尝己报拒旁止残母消短符给缺节若落試退须거문취푼`.
   - Size change: SerifSC VF `+17,688` B, SansSC VF `+12,256` B, SerifKR VF `+15,436` B, SansKR VF `+9,064` B; the 12 static files `+5,516`–`+10,500` B; total over all 16 font files `9,782,028` → `9,934,204` B (`+152,176` B).
   - `font subset sha` stores no hash constant: it re-cuts the four VF files from the current text and compares their sha256 with `app/assets/fonts/`. Re-running the two commands above and replacing those 16 files is the record update.

6. Charset rule
   - Charset source is `collect_chars()` in `scripts/subset_fonts.py`: the five locale files, every other `app/assets/*.json`, the engine `src/**/*.rs` and `patches/**/*.toml`, printable ASCII and `EXTRA_CHARS`.
   - Over-inclusion is deliberate. Core strings are collected as all non-ASCII characters, including test-only strings, comments and rarely drawn warn lines; do not filter them by `#[cfg(test)]` or reachability, and do not trim `EXTRA_CHARS`.
   - Do not narrow the charset to save bundle size. The saved bytes are small; one missing glyph in a log line or a locale string renders as a tofu box. `font subset sha` and `glyph guard` (pre-push) check the cut against the current text.
