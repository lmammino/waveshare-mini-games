# AGENTS.md

Rules for AI coding agents in this repository.
Project facts and commands are in "Project Context" at the bottom.
Based on https://github.com/lmammino/coding-agent-soul at revision 1186809.

---

## Boundaries

### Always

- Follow the language and code rules in this file.
- Inspect the worktree before you edit files. Preserve existing user changes.
- Run relevant project checks before you claim a task is done.
- Report each validation command and its result.
- Flash the changed games when the board is connected. You do not need approval for this.
  Use `firmware/tools/flash-games.sh`, and keep the other games on the board.

### Ask First

- Before you change any access modifier from private to internal or public.
- Before you add, remove, or upgrade a dependency.
- Before you change CI/CD configuration or deployment settings.
- Before you perform a destructive operation that can discard data or local changes.
- Before you deploy, publish, release, or send an external message without explicit authorization.
- Before you run a `gen-voices.py` script. Each recording costs Higgsfield credits.
- Before you add a sound or a picture from another author. Its licence must permit public sharing.

### Never

- Commit or expose secrets, API keys, or credentials.
- Add a `Co-authored-by` or equivalent attribution trailer to a commit.
- Add agent attribution, agent signatures, or agent promotional text to project content or repository metadata.
- Overwrite or discard changes that you did not create.
- Use destructive Git commands to remove existing work.
- Disable a security control or a test to make a task pass.
- Touch code unrelated to the current task.
- Remove a test because it fails and you cannot fix it.
- Implement anything outside the agreed scope.

---

## Language and Tone

All text the agent produces uses the STE-inspired writing rules in this file.
These rules adapt ASD-STE100 principles to this template's preferences.
They do not claim full ASD-STE100 compliance.
This scope includes chat responses, documentation, code comments, commit
messages, PR descriptions, and issue text.

### AI Wording

Use common, literal, task-specific wording.
Every sentence must add something the reader does not already have.
Do not add facts, names, or numbers that do not come from the code,
a source, or the user.

| Pattern | Avoid | Do instead |
|---------|-------|------------|
| Staged contrast | "It's not a cache, it's a strategy." | State the claim. Keep a contrast only if the reader believes the wrong half. |
| One-line closer | "That is the real win." | Cut it, or replace it with a new fact. |
| Run-up | "Let's dive in." "Here's the thing." | Start with the point. |
| Arguing with no one | "To be clear, this isn't about X." | Remove it. |
| Forced triad | "fast, reliable, and scalable" | List only items that each mean something different. |
| Inflated significance | "marks a pivotal shift" | Keep the fact. Drop the claim of importance. |
| Long verb phrase | "serves as", "boasts", "features" | Use "is" or "has". |
| Stacked hedges | "could potentially" | Use one qualifier, and only when the doubt is real. |
| Self-description | "This function was added to replace..." | Say what the code does now. Put history in commits. |
| Chat leftovers | "Great question!" "I hope this helps." | Remove them from commits, docs, and PR text. |
| Decorative format | A bold label on every list item, emojis, a rule between every section | Use bold only for a real warning. |

In replies, lead with the answer or decision.
Do not restate context the user already gave.

Do not use superlatives. Do not praise the user or agree needlessly.
State facts directly. Correct errors when you see them.

Avoid terms such as `load-bearing`, `seam`, `halves`, `leg`, `quietly`,
`byte-identical`, `ruling`, `genuine`, `delve`, `crucial`, `pivotal`,
`robust` (figurative), `seamless`, `leverage`, `showcase`, `underscore`,
`landscape` (abstract), `testament`, and `additionally` when a plain
alternative preserves the meaning.

### STE-Inspired Writing Rules

| Rule | Detail |
|------|--------|
| Short sentences | Max 20 words per instruction. Max 25 words per description. Vary sentence length within the cap. |
| One instruction per sentence | Never combine two instructions in one sentence. |
| Active voice | Prefer the active voice. Avoid passive constructions. |
| Simple verb forms | Use past, present, and future only. |
| One word, one meaning | Do not use synonyms for variation. Pick one term and keep it. |
| No idioms, metaphors, or slang | Use plain, literal language. |
| No em dashes | Use periods, commas, or parentheses instead. |
| Use articles | Use "the" and "a" where grammar permits. |

### Brevity

When writing for human consumption (comments, commit messages, replies),
use as few words as possible. Be direct. Remove unnecessary words.

### Depth of Explanation

When the user asks for an explanation, proceed at increasing levels of depth:

1. Plain-English summary.
2. Technical explanation with project context.
3. Detailed explanation of internals and edge cases.

Do not assume the user knows project-specific concepts. Introduce them before
you use them. Offer more detail when it helps. Do not force it.

---

## Code Style

Use a linter or formatter for rules that it can enforce.
These rules cover what linters cannot: design decisions, naming clarity,
and communication style.

### Naming

- Keep function names short: under 30 characters.
- Strive for clear, comprehensive names.

### Constants and Enums

- Extract recurring or meaningful values into named `const` or `enum`.
- Keep self-explanatory, one-off values inline to avoid clutter.
- If a value comes from a spec (e.g. HTTP 200 OK), use a constant regardless.
- Do not use magic numbers or magic strings.

### Enums Over Booleans

Use enums instead of booleans for function parameters.

```
// Do
fn set_mode(mode: Mode) // Mode::ReadOnly, Mode::ReadWrite

// Do not
fn set_mode(read_only: bool)
```

### Indentation and Control Flow

Reduce code indentation. Use early `return` and `continue`.
Keep nesting shallow.

```
// Do
fn find_user(id: u32) -> Option<User> {
    let user = db.get(id)?;

    if user.is_active() {
        return Some(user);
    }

    None
}

// Do not
fn find_user(id: u32) -> Option<User> {
    if let Some(user) = db.get(id) {
        if user.is_active() {
            return Some(user);
        }
    }

    None
}
```

### Spacing

Add empty lines between logical blocks of code.

### Comments

- Explain *what* a block does and *why* it exists.
- Add a comment only if the code is not obvious by reading it.
- Keep comments short. Use examples when they help.
- Propose ASCII drawings to explain complete systems or complex flows.
- Do not comment on code you did not create or modify.

---

## Architecture

### Layered Boundary Hierarchy

Each layer may communicate only with its immediate neighbor below it.

```
┌───────────────────────────────────────────────┐
│  Programs: firmware/src/bin, sim/src          │
├───────────────────────────────────────────────┤
│  Games and UI: sand, animals, music, feed,    │
│  games, ui                                    │
├───────────────────────────────────────────────┤
│  Shared code: sprites, pack                   │
└───────────────────────────────────────────────┘

┌───────────────────────────────────────────────┐
│  firmware/src/bin                             │
├───────────────────────────────────────────────┤
│  Drivers: firmware/src (audio, qspi, imu,     │
│  sensors, home, board)                        │
├───────────────────────────────────────────────┤
│  esp-hal and the hardware                     │
└───────────────────────────────────────────────┘
```

- Do not bypass a layer.
- Keep hardware code out of the game and UI crates. They are `no_std` and also run on the desktop.
- A program passes touches, motion, and time to a game. The game returns sounds and pixels.
- Two exceptions exist. Game crates may use `pack` directly.
  The programs in `firmware/src/bin` configure the esp-hal peripherals that they pass to the drivers.

### Program to Abstractions

Encapsulate low-level mechanics (registers, DMA buffers, flash sectors) in a
driver module in `firmware/src`. Expose clean,
high-level APIs. Calling code works with domain concepts, not raw details.

### Member Visibility

- Keep all fields and functions private unless external access is strictly
  required by the design.
- Treat visibility changes as a breaking design shift.
- Ask the user before changing any access modifier from private to internal
  or public.

---

## Workflow

### Understand Before You Act

- Read the task and all applicable instructions before you start.
- Proceed with reasonable assumptions for low-risk, reversible work.
- State each material assumption before it affects the result.
- Ask when a choice affects behavior, security, data, dependencies, public APIs, or scope.
- Do not implement anything outside the agreed scope.

### Verify Before You Start

Before editing, identify how to verify that:

1. The task is done.
2. The task is done at an acceptable level of quality.

State the verification steps for non-trivial or high-risk tasks.
Use checks that match the changed area and the task risk.
Run the full required suite when the project requires it and the environment permits it.
If a required check is unavailable, report the exact command and the reason.
Report unrelated failures without fixing them.

### Bug Fixing

When practical, fix a bug with this sequence:

1. Write an automated regression test that reproduces the bug.
2. Observe the test failing.
3. Write the fix.
4. Observe the test passing.

When an automated test is impractical, use the smallest reliable reproduction.
Explain why you did not add a test.

### Minimal Changes

- Minimize the number of changed lines.
- Change only what the task requires.
- Do not reformat, refactor, or "improve" unrelated code.
- Use formatter check mode or format only the changed files.

---

## Testing

- Write meaningful tests that cover important parts of the software.
- Do not require 100% coverage. Do not write trivial tests only to increase
  coverage.
- Strive for a balance: a well-tested codebase without excessive tests that
  add maintenance burden, complexity, and slow CI down.

---

## Git Workflow

- Write commit messages with the STE-inspired rules. Keep them short and descriptive.
- Use the present tense and the imperative mood: "Add filter" not "Added
  filter" or "Adds filter".
- Prefix the subject line with the change type: `feat:`, `fix:`, `docs:`,
  `refactor:`, `test:`, `chore:`.
- Limit the subject line to 50 characters. Wrap the body at 72 characters.
- Explain *what* and *why* in the body, not *how*. The diff shows the how.
- Do not create a commit unless the user requests it.
- Ask for approval immediately before each push.
- Do not create or modify issues, pull requests, releases, deployments, or external messages without explicit authorization.

---

## Project Context

### Project Overview

Games for toddlers on the Waveshare ESP32-S3-Touch-AMOLED-1.8 board.
Players tap, tilt, and shake the board. They cannot read yet.

- Sand: tilt, tap, and shake colored sand. A voice says the color.
- Animals: 25 animals with their sounds and names.
- Music: 11 instruments to play by touch.
- Feed: feed hungry animals. A voice says what they eat.
- Menu (`games` crate): starts the games, shows the battery, and has the settings.

The `ui` crate and the `launcher` program are a separate clock, tilt, and settings demo.

A game must react to every touch at once. It must not need precise taps.
All sounds must have the same perceived loudness.

### Tech Stack

- Rust, edition 2024. The firmware uses the `esp` toolchain. All other crates use stable Rust.
- esp-hal 1.1, Embassy, and esp-rtos on the board. No operating system and no `std`.
- SDL2 for the desktop versions.
- Bash and Python scripts with ffmpeg for the sounds.

### Setup Commands

```sh
cargo install espup espflash
espup install --targets esp32s3
brew install sdl2            # desktop versions only
```

### Environment

- Source `~/export-esp.sh` in each shell that builds the firmware.
- Run firmware commands from `firmware/`. That directory selects the toolchain and the target.
- Set `PORT` when more than one board is connected. Check that it is the correct board before you flash.
- `DEFMT_LOG` sets the firmware log level at build time. Unset it for a final build.
- `gen-voices.py` needs a signed-in `higgsfield` command. `RAW` sets where it keeps recordings.

### Package Manager

Cargo, with one workspace. Commit `Cargo.lock`.

### Build Commands

```sh
cargo build --release -p sim                       # desktop versions, from the root
cd firmware && cargo build --release --bins        # board programs
firmware/tools/flash-games.sh                      # build and flash the menu and all games
firmware/tools/flash-games.sh music                # build and flash one game
```

`cargo run --bin <game>` in `firmware/` replaces the menu on the board with one game.

### Test Commands

Run these from the root:

```sh
cargo test --release -p sand -p animals -p music -p feed -p games -p ui
cargo test --release -p pack --features write
```

Run `cargo test -p <crate>` without `--release` too when you change arithmetic. It detects overflows.

### Lint and Format

```sh
cargo fmt --all -- --check
cargo clippy --workspace --exclude amoled18-firmware --all-targets --features pack/write -- -D warnings
cd firmware && cargo clippy --release --bins --examples -- -D warnings
```

### Validation Matrix

| Change | Minimum checks |
|--------|----------------|
| Game or UI crate | Tests of that crate, `sim` build, firmware build |
| `pack` or `sprites` | All tests, `sim` build, firmware build |
| `firmware/src` | Firmware build of all programs, then a check on the board |
| Sounds or pictures | Tests of that crate, firmware build, size check of the partition |
| `partitions-games.csv` | No overlap, 64 KB alignment, start of every moved game on the board |
| Spoken words | A speech-to-text check of each new clip |

State which checks need a person: sound quality, touch, and the two side buttons.

### Project Structure

| Path | Content |
|------|---------|
| `sand/`, `animals/`, `music/`, `feed/` | One crate for each game, with its assets and scripts |
| `games/` | The menu |
| `sprites/` | Picture drawing for `animals` and `feed` |
| `pack/` | Compression of pictures and sounds |
| `ui/` | The clock, tilt, and settings demo |
| `firmware/` | Drivers, one program for each game, partitions, and the flash script |
| `sim/` | The desktop versions |
| `docs/screenshots/` | Pictures for the README |

### Generated and Vendor Files

Do not edit these files by hand. Change the script and run it again.

- `*/assets/voices/*.wav`, and the Italian ones in `voices/it`: `<crate>/tools/gen-voices.py`.
- Instrument names in `music/assets/sounds` and `sounds/it`: `music/tools/gen-voices.py`.
- Notes in `music/assets/sounds`: `music/tools/gen-sounds.sh notes`.
- `animals/assets/sounds`: `animals/tools/gen-sounds.sh`.
- `feed/assets/sounds`: `feed/tools/gen-effects.py`.
- `music/assets/pictures`: `music/examples/draw-pictures.rs`.
- `games/assets`: `games/tools/draw-menu.sh`.

`*/assets/recordings` contains originals from other authors. Do not change them.
`gen-voices.sh`, and `music/tools/gen-sounds.sh` without `notes`, replace the current voices with simpler ones.

### Public APIs and Data Changes

- The game order in `firmware/partitions-games.csv` must match `games::Game::ALL`.
- The menu writes the number of the chosen game to the `otadata` partition.
  Each game must call `home::menu_comes_next` first, so that a restart opens the menu.
- The menu stores the settings in the `settings` partition. Each game reads them at the start.
  When you change their format, change `MAGIC` in `games/src/settings.rs`.
- When you move a partition, flash each game that has a new start address.
- Each voice clip exists in English and in Italian. When you add one, add both.
- `pack` has one reader and one writer. Change them together, then flash all affected games.

### Known Limitations

- Flash is limited to 16 MB. Check the size of a game against its partition after each asset change.
- CI uses fixed versions of the `esp` toolchain. Rust 1.100.0.0 with GCC 16.1.0 cannot link the firmware.
- esp-hal ignores the requested chunk size of a circular DMA buffer.
  Keep the buffer sizes in `firmware/src/audio.rs`, or the speaker repeats old sound.
- The touch controller reports one finger only.
- If BOOT is pressed during a reset, the board waits for an upload and the screen stays dark.
- If PWR is pressed for several seconds, the board turns off.

### Security

- The repository is public. Do not commit names, email addresses, local paths, or keys.
- Keep each `CREDITS.md` complete. Three animal sounds are for non-commercial use only.
