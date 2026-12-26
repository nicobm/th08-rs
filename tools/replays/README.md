# Replay fixtures

This directory bundles 40 original-game replay saves used by the codec tests and
the `replay-parity` oracle:

- 3 session fixtures restored from upstream `kauri-off/th08-rs`
  (GPL-3.0-only, commit `7eb235211e71de8d48906908195bfd66ca75068d`).
- 37 user-provided community replays (Normal/Lunatic, all present shot types,
  full clears, partial runs and a practice-6A run).

They contain no game executables or copyrighted data files. `manifest.json`
records every replay's source, shot, difficulty, stages, score, player, date,
tag, SHA-256 and optional route/practice metadata.

| File | Provenance | SHA-256 | Contents |
| :--- | :--- | :--- | :--- |
| `gameover_save_th8_02.rpy` | `specs/data/sessions/gameover_save/replays/th8_02.rpy` | `1cf8f734f8ad9d0babf76f60df7d5a659ce93282f03cddf070cfd9dbc6c39e16` | Saved replay "PO", 31,620 points, Normal, Stage 1 |
| `hiscore_entry_start_th8_01.rpy` | `specs/data/sessions/hiscore_entry/start/replay/th8_01.rpy` | `1cf8f734f8ad9d0babf76f60df7d5a659ce93282f03cddf070cfd9dbc6c39e16` | Initial slot No. 01 replay before overwrite (same bytes as the game-over replay) |
| `hiscore_entry_th8_01.rpy` | `specs/data/sessions/hiscore_entry/replays/th8_01.rpy` | `412e9a97e9a0a598207e2d817863501b8665b4b5a38dd2aa06d822be874348c3` | Overwritten replay "PN", 306,620 points, Normal, Stage 1 |
| `th8_udaaab.rpy` | User-provided (`xdg-downloads`) | `249f3112bf46a00fbd7a4a12aaa50aa28bdb773823e2fcc213d178ecc6c9f400` | Full Normal Youmu clear (stages 1–3, 4B, 5, 6A), player "L", 600,534,130 points, 2021-08-24 |

The remaining 36 user-provided community replays are listed in
`manifest.json`; all 40 fixtures are covered by
`tools/verify-ledger/replays.tsv` and the codec tests
(`replay::replay_format_tests::kauri_replay_fixtures_validate`,
`community_fullrun_replay_validates`, `all_bundled_replay_fixtures_validate`).

Current parity sweep: **37 / 40** replays and **197 / 210** stages exact. The
three desync fixtures are `th8_udBi01.rpy` (practice 6A clear-bonus difference),
`th8_udKt15.rpy` and its byte-identical duplicate `th8_udLz04.rpy` (Stage 1
game over).

Run the headless 1:1 replay parity oracle against your local TH08 assets:

```bash
cargo run --release --bin replay-parity -- --assets /path/to/touhou8_assets
```

The oracle plays every bundled `.rpy` to natural completion and checks each
stage end score, stage order and final score against the recording header;
observed playback frames and expected input-stream frames are printed next to
each result.
