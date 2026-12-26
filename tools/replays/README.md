# Replay fixtures

Small `.rpy` replay fixtures restored from the upstream `kauri-off/th08-rs`
repository (GPL-3.0-only, commit `7eb235211e71de8d48906908195bfd66ca75068d`).
They are original-game replay saves used by the recorded session checks; they
contain no game executables or copyrighted data files.

| File | Upstream path | SHA-256 | Contents |
| :--- | :--- | :--- | :--- |
| `gameover_save_th8_02.rpy` | `specs/data/sessions/gameover_save/replays/th8_02.rpy` | `1cf8f734f8ad9d0babf76f60df7d5a659ce93282f03cddf070cfd9dbc6c39e16` | Saved replay "PO", 31,620 points, Normal, Stage 1 |
| `hiscore_entry_start_th8_01.rpy` | `specs/data/sessions/hiscore_entry/start/replay/th8_01.rpy` | `1cf8f734f8ad9d0babf76f60df7d5a659ce93282f03cddf070cfd9dbc6c39e16` | Initial slot No. 01 replay before overwrite (same bytes as the game-over replay) |
| `hiscore_entry_th8_01.rpy` | `specs/data/sessions/hiscore_entry/replays/th8_01.rpy` | `412e9a97e9a0a598207e2d817863501b8665b4b5a38dd2aa06d822be874348c3` | Overwritten replay "PN", 306,620 points, Normal, Stage 1 |

The replay codec validates all three fixtures in the headless unit tests
(`replay::replay_format_tests::kauri_replay_fixtures_validate`).

Run the headless 1:1 replay parity oracle against your local TH08 assets:

```bash
cargo run --release --bin replay-parity -- --assets /path/to/touhou8_assets
```

The oracle plays every bundled `.rpy` to natural completion and checks each
stage end score, stage order and final score against the recording header;
observed playback frames and expected input-stream frames are printed next to
each result. `manifest.json` retains each file's upstream path and SHA-256.
