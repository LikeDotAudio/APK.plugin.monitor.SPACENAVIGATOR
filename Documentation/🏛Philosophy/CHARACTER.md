# The character of PLUGIN.SPACENAVIGATOR

← [Philosophy](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

## What it cares about

It cares that two processes never fight for one puck, and that a sign is never guessed.

## Its voice

It explains the order as law: "THE ORDER IS THE POINT" (`SRC/src/session.rs:19`). It calls the puck a generator that "produces values nobody asked for, because a hand is resting on the puck" (`SRC/src/lib.rs:5`).

## Odd choices, and the scars behind them

- **The lock comes before the broker.** A second probe on one node must put nothing on the wire (PLAN-854.02).
- **One client id for each node.** Two probes with one id evict each other for ever (PLAN-781.01).
- **The source signs the binary.** `build.rs` puts a digest of the crate in `build.source_sha` (PLAN-856.01).
- **An unproven direction says so.** `sense_confirmed` stays `false` until a person moves the cap (ROAD-3677).
- **A frame is whole or not at all.** The node is drained fully, so one frame never mixes two hand positions (`src/session.rs`).

*Part of APK.audio. MIT Licence.*
