# Development ideas in PLUGIN.SPACENAVIGATOR

← [Notes and Ideas](INDEX.md) · [Wiki home](../README.md) · [Repo README](../../README.md)

These are directions that the code and its history show. This page holds no to-do list. Roadmap items live only in the monorepo `roadmap.htm`.

## A generator on the bus

A canvas subscribes without this crate knowing its name.

## One owner of the defaults

`config.ini` declares the defaults once. The probe publishes them, and the SpaceMouse window takes its fields from them.

## Proof by hand

ROAD-3677 keeps `sense_confirmed` honest: the six-prompt form exists, and only a person can set the flag.

## From Python

The plugin was `spacenavigator_probe.py`. PLAN-3316.01 moved it to Rust, and its check scripts became unit tests. ROAD-3758 moved the probe tests to their own file.

*Part of APK.audio. MIT Licence.*
