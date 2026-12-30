# PRODUCT.md

## Product

Navigate. A local-first desktop search engine that indexes every file on the machine in place and finds any of them from one keystroke. Working title, subject to change before release.

## One-liner

Every file on your machine, one keystroke away.

## Audience

Power users on Windows who lose files: developers with deep folder trees, students, hoarders of downloads and screenshots, anyone who has re-downloaded something they already owned because Windows search did not find it. Secondary: macOS users after the Windows release. Tertiary: Android users.

## The one action the landing page drives

Download the early build. Secondary: read the plan.

## Proof the product can offer

- The design itself: deterministic, offline, zero-cost. These are commitments we can state as facts because we control them: no network stack is even linked into the release binary.
- Honest targets, clearly labeled as targets, never as measured benchmarks. The landing page ships a "targets, not benchmarks" warning in the hero, the same honesty move the reference site uses.

## What the page must never do

- Invent a metric, testimonial, logo wall, or case-study count.
- Claim speed as measured before it is measured.
- Hide that the product is pre-implementation.

## Tone

Deadpan, lowercase, declarative, confident. Model: blood-lang.org copy voice ("a stupidly fast language for building anything."). Our version: "a file finder for your whole machine. no cloud. no ai. no accounts."

## Visual direction

Pinned by the owner: the taste of https://blood-lang.org/ — near-black paper (#090909), ink-grain texture, ruby-red stamps (#ff1739 / #80031f) used only as signals, everything lowercase, generous whitespace, honest warning strip in the hero. Three variants were built: reference-inherited, editorial, and terminal. See landing/README.md.

## Privacy stance

All data stays local. The release binary performs zero network calls. The index is a plain SQLite database in a standard OS data directory; disk encryption protects it. Optional passphrase-encrypted index (SQLCipher) is a later feature.
