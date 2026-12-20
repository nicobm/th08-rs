# Documentation

Reference documents for the port. Behaviour itself is described only in the numbered specifications in
[`specs/`](../specs/); everything here is about the port, its decisions and its status.

| Document | Contents |
|---|---|
| [PLAYING.md](PLAYING.md) | for players: install, where the game files go, saves, controls |
| [STATUS.md](STATUS.md) | what works, known differences from the original, what is next |
| [AUDIT.md](AUDIT.md) | claim-by-claim verification audit and unperformed checks |
| [DECISIONS.md](DECISIONS.md) | technical choices (libraries, rendering, assets, timing) and why |
| [PARITY_POLICY.md](PARITY_POLICY.md) | what "identical to the original" means for logic and for drawing |
| [FORMATS.md](FORMATS.md) | short reference of the file formats the port reads and writes |
| [parity/](parity/README.md) | draw parity result and the accepted difference classes |
| [ARCHITECTURE.md](ARCHITECTURE.md) | the architecture as built: crates, frame flow, host interface, how determinism is checked |
| [research/RE_SPEC_METHODS.md](research/RE_SPEC_METHODS.md) | how other projects document reverse-engineering results |

Elsewhere in the repository:

- [`../tools/README.md`](../tools/README.md): every tool binary and support library, and who can run it.
- [`../specs/`](../specs/): the specifications, the only source of truth for behaviour.
