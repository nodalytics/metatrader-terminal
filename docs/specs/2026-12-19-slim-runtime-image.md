# Slim runtime image

## Intent

The published image is **7.0 GB on disk**. Measured on 2026-12-19 against
`sha-b5d3fb2`, about **3.4 GB of that cannot affect a single API response** -
it is a wheel-building toolchain and a web browser, carried into production
because of how the image is assembled rather than because anything runs them.

`2026-12-18-rust-bridge-design.md` already owns removing Python from the Wine
prefix and lists "switch the image" as its last phase. This document is the
part that design never sizes: the prefix's Python is **398 MB**, and the base
image it is installed with costs **eight times** that. Replacing the
interpreter without replacing the base leaves most of the weight in place.

## What the image is made of

Measured inside a throwaway container with no volume mounted, so these are the
image's own bytes and not runtime accumulation:

| Component | Size | Runtime need |
|---|---|---|
| `drive_c/windows` - Wine's own Windows tree | 1.7 GB | **required** |
| `/opt/wine-devel` | 1.8 GB | none: build-time headers and libs |
| `Program Files (x86)/Microsoft` | 1.3 GB | none: Microsoft Edge |
| `/usr/lib` | 1.1 GB | required (Wine, X, noVNC) |
| `drive_c/Metatrader-5` | 409 MB | **required** |
| `drive_c/Python` (306 MB of it `site-packages`) | 398 MB | only because the bridge is Python |

Two of those deserve naming, because neither is a dependency anyone chose:

**`/opt/wine-devel` is 1.8 GB, 1.7 GB of it `lib/`.** It is present because the
base is `tobix/pywine:3.13`, an image whose purpose is *building Windows Python
wheels*. The bridge needs it only to run `wine pip install` at build time. A
runtime image needs Wine, not Wine's development tree.

**`Program Files (x86)/Microsoft` is Microsoft Edge** - 974 MB `EdgeCore` plus
285 MB `EdgeUpdate`. It arrives with the terminal, which embeds WebView2 for
its Market and News tabs. A bridge driven entirely over a pipe never opens a
tab. This was found by measuring, not by reading the Dockerfile, which never
mentions it.

The largest Python packages are `pandas` 70 MB, `numpy` 35 MB plus 21 MB of
`numpy.libs`, `twisted` 34 MB, `sqlalchemy` 19 MB and `PIL` 16 MB. They come
from the inherited `assets/requirements.txt`, not from the API's own
requirements.

## Goals

- **Under 4 GB**, from 7.0 GB, with the floor stated plainly below.
- Every removal independently verifiable: the terminal starts, logs in, reports
  its build, and the endpoint tests pass.
- Each of the three reductions ships on its own and can be reverted by one
  image tag.
- The REST contract is untouched. Consumers are unmodified by this work.

## Non-goals

- **Getting out of Wine.** Settled in the bridge design and not reopened here:
  the pipe is a Windows object living in the prefix.
- **Changing the REST surface.** A better interface is a separate argument.
- **The history database.** `Bases` in the runtime volume measured **139 GB**
  on 2026-12-19, twenty times this entire image. It is a volume, so no image
  change touches it, and it is the larger problem. Deliberately a separate
  document.
- Shrinking the terminal or Wine themselves. Both are required and neither is
  ours.

## Anti-goals

- **An image that boots but cannot trade.** Size is worthless if a removed
  library turns out to be loaded lazily by the terminal on its first order.
  Every stage is verified against a demo account before the next one starts.
- **One commit that does all three.** If the image stops working, three
  simultaneous removals cannot be bisected.
- A smaller image that takes longer to build than the pull it saves.

## The floor

Wine 1.7 GB + terminal 409 MB + Linux libraries 1.1 GB is **about 3.2 GB**
before anything of ours is added. A target under 4 GB leaves room for the
binary and the VNC stack; a target under 3 GB would mean cutting Wine or the
terminal, which this does not attempt.

## Approaches considered

1. **Prune `requirements.txt` only.** Drop `twisted`, `sqlalchemy`, `PIL` and
   whatever else the API never imports. Available today, needs no Rust, and
   recovers perhaps 70 MB - a fiftieth of what is actually there. Worth doing,
   nowhere near sufficient, and it leaves the interpreter and therefore the
   base in place. **Rejected as the whole answer, kept as a free side effect.**

2. **Squash or multi-stage the existing Python image.** The final stage is
   already `FROM scratch` with one `COPY --from=build / /`, so the layers are
   already flat. There is nothing left to squash: the bytes are present because
   something put them in the prefix, not because a layer remembers deleting
   them. **Rejected - the problem is contents, not layering.**

3. **Keep pywine, delete `wine-devel` and Edge in a cleanup step.** Recovers
   3.1 GB without touching the bridge. Tempting, and it is where stages 1 and 2
   below come from. But deleting the development tree out from under an image
   whose build step is `wine pip install` means the build depends on something
   the result forbids, and every rebuild re-downloads it. **Rejected as an end
   state, adopted as the first increment.**

4. **Plain Wine base plus a static Rust binary.** The bridge stops being a
   Python program, so nothing needs pywine, `wine-devel` never enters, and
   `site-packages` has no reason to exist. This is the end state the bridge
   design was already heading for; this document supplies the image half.
   **Chosen.**

## Design

Three stages, in this order, each its own pull request and its own tag.

### Stage 1 - delete Edge (1.26 GB, no Rust)

Remove `Program Files (x86)/Microsoft/EdgeCore` and `EdgeUpdate` after the
terminal is installed. Independent of everything else in this document and the
single largest win per line changed.

The risk is specific and testable: if the terminal loads WebView2 lazily, the
failure appears when something opens a tab, not at start-up. Verification is
therefore not "it started" but the full endpoint suite plus an order placed and
closed on a demo account.

### Stage 2 - leave the pywine base (1.8 GB)

Possible only once no build step runs `wine pip install`, which is what the
bridge port delivers. Build on a Wine image without the development tree. The
prefix still needs whatever winetricks verbs the terminal requires; those are
installed explicitly rather than inherited, which also makes them visible for
the first time.

### Stage 3 - remove Windows Python (398 MB)

Falls out of the port rather than being separate work: with the bridge a single
binary, the interpreter and its 306 MB of `site-packages` have no consumer.
This is phase 5 of the bridge design, and its prerequisites are that design's
phases 3 and 4.

### Building the binary

A builder stage cross-compiles to `x86_64-pc-windows-gnu` - the target
`rust.yml` already checks on every push - and the runtime stage copies in the
resulting executable and nothing else. The Rust toolchain never reaches the
published image, which is the property pywine does not have.

The crate is ready for this: the bridge design records **24 of 24** protocol
calls already implemented, with `initialize`, `shutdown` and `last_error`
replaced by construction.

## Verification

Size is the easy half and proves nothing on its own. Each stage must show:

- `docker images` on the new tag, against 7.0 GB.
- The terminal starts, authorises, and reports its build over `/health` - noting
  that health is a cached flag, so it answers false until one data request warms
  it, and a green read needs that request first.
- The endpoint tests pass **unchanged**. They are the contract.
- An order placed, modified and closed on a demo account. Stage 1's lazy-load
  risk is invisible to read-only checks.
- A rebuild from a clean cache, timed. An image that is 3 GB smaller and 40
  minutes slower to build has moved the cost, not removed it.

## Left to the builder

- Which Wine base replaces pywine, and which winetricks verbs the terminal
  actually needs - the current prefix inherited them, so they have never been
  enumerated.
- Whether the noVNC and X stack stays. Keeping VNC is a deliberate standing
  decision for diagnosing a terminal that will not log in, and this document
  does not reopen it.
- Whether `assets/requirements.txt` is pruned on the way past or deleted whole
  at stage 3.

## Open questions for the operator

- **Stage 1 can ship before any Rust work.** It is 1.26 GB for a two-line
  change and a demo-account test. Worth doing now, or held so the image changes
  once?
- The 139 GB `Bases` volume is the larger number by a factor of twenty. This
  document deliberately does not address it; it should not stay unaddressed.
