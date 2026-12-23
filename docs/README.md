# Documentation

Reference documents for the port. Behaviour itself is described only in the numbered specifications in
[`specs/`](specs/); everything here is about the port, its decisions and its status.

| Document | Contents |
|---|---|
| [PLAYING.md](PLAYING.md) | for players: install, where the game files go, saves, controls |
| [STATUS.md](STATUS.md) | what works and known differences from the original |
| [AUDIT.md](AUDIT.md) | claim-by-claim verification audit and unperformed checks |
| [DECISIONS.md](DECISIONS.md) | technical choices (libraries, rendering, assets, timing) and why |
| [PARITY_POLICY.md](PARITY_POLICY.md) | what "identical to the original" means for logic and for drawing |
| [FORMATS.md](FORMATS.md) | short reference of the file formats the port reads and writes |
| [parity/](parity/README.md) | draw parity result and the accepted difference classes |
| [ARCHITECTURE.md](ARCHITECTURE.md) | the architecture as built: crates, frame flow, host interface, how determinism is checked |
| [CIRNO_MODULES.md](CIRNO_MODULES.md) | Cirno-Labs `src/*.cpp` unit map, order and migration status |
| [arch/](arch/ARCH_SUMMARY.md) | historical upstream design record: rewrite plan, mobile/web, packed data, i18n and UI notes |
| [research/RE_SPEC_METHODS.md](research/RE_SPEC_METHODS.md) | historical research note comparing reverse-engineering documentation methods |

The `arch/` documents and [`UI_RULES.md`](UI_RULES.md) are upstream design/research
records restored from `kauri-off/th08-rs`; they describe features of the broader
multi-platform lineage (mobile/web targets, launcher UI, translated packs, repacked
game data) that are not part of this Linux-only Wayland port. The current behaviour
and architecture are documented by [`specs/`](specs/) and the other live documents above.

Elsewhere in the repository:

- [`../tools/README.md`](../tools/README.md): every tool binary and support library, and who can run it.
- [`specs/`](specs/): the specifications, the only source of truth for behaviour.
