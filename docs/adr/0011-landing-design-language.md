# ADR-0011: Landing page design language from blood-lang.org

Status: Accepted (2026-12-30)

## Context

The owner pinned the taste of https://blood-lang.org/ for the landing page: near-black paper (#090909), ink-grain texture with turbulence-filtered stamped words, ruby reds (#ff1739, #80031f) used only as signals, everything lowercase, deadpan declarative copy, an honesty warning in the hero, and measured-numbers bands. The product's own pitch is honest local search, so the reference's honesty devices map directly: its pre-alpha warning becomes our "targets, not benchmarks" warning.

## Decision

The landing page inherits that design language, adapted with its own wordmark, palette discipline (red as signal only), and copy voice: lowercase, short, declarative. Three variants were built for comparison: reference-inherited (`/`), editorial (`/editorial`), and terminal (`/terminal`). The owner picks one; the winner becomes `/`. The site makes zero third-party requests and loads no external fonts, consistent with the product's no-network ethos.

## Consequences

- Distinctive, committed look; not generic AI-default landing style.
- The reference's canvas/GPU ink effects are not copied wholesale; texture is achieved with cheap SVG filters, so the page stays fast and static-first.
- Honesty rules bind the copy: every number labeled target or measured, never invented.
