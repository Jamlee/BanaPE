---
name: banape-i18n
description: Five-locale key tables, placeholders, interface language resolution and preference storage. Use when adding copy or keys, changing language switching, or touching locale code.
---

# i18n and interface language

## Key table

- Five locales: `en`, `zh-CN`, `ja`, `ko`, `ru`. Key sets must be equal, placeholder sets must be
  equal, and no value may be empty.
- The shipped copy is `app/assets/i18n`. The loader keeps a second copy in `assets/i18n` because
  `include_str!` resolves next to the source file; the two must stay byte-identical, and the gate fails
  the moment they drift.
- Remove a key from all five at once. Removing it from one and leaving `toolbar.utilities` behind in
  the others is M4.
- Product names (`Paint`, `VC++ Runtime`) stay in Latin script in `ru`. Do not machine-translate them.

## Language resolution

- Order: `BANAPE_LOCALE` (gates and pixel baselines) → saved choice → the first *supported* entry of
  the system's preferred-UI-language list → `en`.
- Read the ordered list, not a single first entry. A machine whose first choice is German and second
  is Japanese must land on Japanese, not English (M5).
- Match the primary subtag only: `zh-Hans-CN`, `zh-TW`, `zh-SG` all mean `zh-CN`.
- An unsupported system language resolves to `en`, never to the first list entry.

## Storage

- The saved choice belongs in `%APPDATA%\BanaPE\prefs.json` as `language`, where `null` means "follow
  the system" (M6). `banape_core::prefs` reads and writes it; `config.json` in the working directory
  is never read for the language. A missing or unreadable file means follow the system.
- A saved tag the interface does not ship resolves to `en` through the normal tag mapping; core
  stores the tag verbatim and does not validate it.

## Fonts follow the language

`ko` switches the family to KR with SC behind it; the other four use SC. Coverage is enforced by the
glyph guard, so a missing subset character fails the gate instead of showing a box.
