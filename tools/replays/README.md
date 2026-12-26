# Replay fixtures

This directory bundles 65 retail 1.00d original-game replay saves used by the
codec tests and the `replay-parity` oracle:

- 3 session fixtures restored from upstream `kauri-off/th08-rs`
  (GPL-3.0-only, commit `7eb235211e71de8d48906908195bfd66ca75068d`).
- 3 user-provided community replays: one full Normal Youmu clear and two full
  Lunatic clears.
- 59 world-record replays from the public `Cirno-Labs/th08` corpus
  (`replays/`, fetched 2026-11-05, commit
  `a90b279730cef11a66feb90535948d2d7b091689`), covering all 12 shot types on
  Easy, Normal, Hard, Lunatic and Extra except the empty Remilia Hard link.

Only replays recorded by the retail 1.00d executable are bundled (tag `0100d`,
840,704-byte executable, checksum `0xA26861B9`). Replays with the `debug`
executable tag or the older 1.00a executable tag are intentionally excluded.
These files contain no game executables or copyrighted data files.
`manifest.json` records every replay's source, shot, difficulty, stages, score,
player, date, tag, SHA-256 and optional route/practice metadata.

| File | Provenance | SHA-256 | Contents |
| :--- | :--- | :--- | :--- |
| `gameover_save_th8_02.rpy` | `specs/data/sessions/gameover_save/replays/th8_02.rpy` | `1cf8f734f8ad9d0babf76f60df7d5a659ce93282f03cddf070cfd9dbc6c39e16` | Saved replay "PO", 31,620 points, Normal, Stage 1 |
| `hiscore_entry_start_th8_01.rpy` | `specs/data/sessions/hiscore_entry/start/replay/th8_01.rpy` | `1cf8f734f8ad9d0babf76f60df7d5a659ce93282f03cddf070cfd9dbc6c39e16` | Initial slot No. 01 replay before overwrite (same bytes as the game-over replay) |
| `hiscore_entry_th8_01.rpy` | `specs/data/sessions/hiscore_entry/replays/th8_01.rpy` | `412e9a97e9a0a598207e2d817863501b8665b4b5a38dd2aa06d822be874348c3` | Overwritten replay "PN", 306,620 points, Normal, Stage 1 |
| `th8_udaaab.rpy` | User-provided (`xdg-downloads`) | `249f3112bf46a00fbd7a4a12aaa50aa28bdb773823e2fcc213d178ecc6c9f400` | Full Normal Youmu clear (stages 1–3, 4B, 5, 6A), player "L", 600,534,130 points, 2021-08-24 |
| `th8_udWg03.rpy` | User-provided | `fd7a243b2ede200e2e4f86e337403ea745e61029d0f2397238519d8aed90b009` | Full Lunatic Reimu&Yukari clear (6 stages), player "Wong", 3,354,236,990 points |
| `th8_udWg04.rpy` | User-provided | `8c524b7ba41e8d84a1c56fbd4e5c91b9794180bf65a74d6cb3de97cdce9afc57` | Full Lunatic Marisa&Alice clear (6 stages), player "OMGWTF!?", 2,014,733,740 points |

The 59 `Cirno-Labs/th08` fixtures are listed individually in
`manifest.json`. All 65 fixtures are covered by
`tools/verify-ledger/replays.tsv` and the codec tests
(`replay::tests::kauri_replay_fixtures_validate`,
`replay::tests::community_fullrun_replay_validates`,
`replay::tests::all_bundled_replay_fixtures_validate`). The bundled parity sweep is
**64 / 65** replays and **314 / 315** stages exact; the one recorded desync is
`th8_udHaSk.rpy` (Stage 4A score 144,140,932 vs recorded 144,140,935, diff −3).

Run the headless 1:1 replay parity oracle against your local TH08 assets:

```bash
cargo run --release --bin replay-parity -- --assets /path/to/touhou8_assets
```

The oracle plays every bundled `.rpy` to natural completion and checks each
stage end score, stage order and final score against the recording header;
observed playback frames and expected input-stream frames are printed next to
each result.
