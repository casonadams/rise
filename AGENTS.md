# AGENTS.md

Engineering standards for coding agents working in `rise`. Every change must produce SOLID, DRY, clean Rust with zero code smells and pass all workspace quality gates.

## Workspace Architecture & Boundaries

Keep crate responsibilities and dependency directions strict:

- `crates/rise-core`: Pure, deterministic fixed-point RTS simulation. Zero I/O, zero wall-clock time, zero OS RNG, zero floating-point math in simulation state or rules. Never iterate `HashMap`/`HashSet` in a way that affects simulation order or hashes; use deterministic ordering (e.g., `BTreeMap` or sorted IDs).
- `crates/rise-net`: Room codes, wire protocol, deterministic lockstep coordinator, and iroh P2P transport. Depends on `rise-core`, never on `rise-render` or `app`.
- `crates/rise-render`: Isometric camera, scene projection, asset manifest, and `wasm32` Canvas2D renderer. Depends on `rise-core`, never on `rise-net` or `app`.
- `app` (`rise-app`): Thin `nsh` UI/runtime shell wiring lobby, HUD, input, network, and rendering. Keep game rules in `rise-core`, networking rules in `rise-net`, and projection/drawing in `rise-render`.
- `vendor/`: Vendored patches (see `vendor/README.md`). Do not modify unless explicitly updating the patch.

## SOLID Principles

- **Single Responsibility (SRP)**: Give every module, struct, and function one clear reason to change. Keep simulation rules, serialization, transport I/O, and rendering separate. If a function mixes parsing, validation, state mutation, and formatting, split those phases cleanly.
- **Open/Closed (OCP)**: Extend behavior via cohesive enums, data tables/specs (e.g., `UnitSpec`, `BuildingSpec`), and traits rather than scattering `if/else` chains across unrelated modules. Match exhaustively on domain enums; avoid catch-all `_ =>` arms on internal enums so the compiler enforces handling new variants.
- **Liskov Substitution (LSP)**: Trait implementations must honor the trait's documented invariants, error semantics, and determinism guarantees. Never implement a trait method with `unimplemented!()`, `todo!()`, or silent no-ops that break caller expectations.
- **Interface Segregation (ISP)**: Keep traits and function parameters narrow. Accept `&[T]`, specific sub-structs, or small focused traits instead of passing entire god-state structs when only a slice of data is needed.
- **Dependency Inversion (DIP)**: Core domain and lockstep logic must not depend on concrete I/O, browser APIs, or runtime handles. Inject external boundaries (transport, clock, entropy, rendering targets) at the edges via traits or explicit inputs/outputs so core logic stays fast and deterministically testable in memory.

## DRY Without Over-Abstraction

- **Single Source of Truth**: Define domain constants, unit/building specs, tick rates, protocol schemas, and validation rules once and reference them everywhere. Never duplicate magic numbers, coordinate transforms, or state invariants across crates.
- **Shared Meaning, Not Coincidental Similarity**: Extract a helper or type when two pieces of code represent the same rule or invariant and must change together. Do not force unrelated concepts into a generic abstraction just because they look similar today.
- **Prefer Data Over Copy-Pasted Branches**: Replace repetitive switch/match arms or nearly identical tests with data tables, declarative specs, or table-driven tests.

## Clean Code & Code Smells to Reject

Refuse to introduce, and clean up in touched code, the following smells:

- **God Functions & High Complexity**: Respect Clippy's `cognitive_complexity` and `too_many_lines` lints without suppressing them. Flatten nested conditionals with early returns, `?`, `let ... else`, and small cohesive helpers.
- **Primitive Obsession**: Use strong domain types (`EntityId`, `FactionId`, `Tick`, `Vec2`, `Resources`, `RoomCode`) instead of raw `u32`/`i32`/`String` parameters that can be transposed.
- **Boolean Blindness & Flag Arguments**: Replace ambiguous `bool` parameters (e.g., `update(true, false)`) with explicit enums or separate functions.
- **Shotgun Surgery & Leaky Invariants**: Enforce invariants at construction and mutation boundaries (smart constructors, validated methods) rather than relying on every caller to remember checks.
- **Silent Error Swallowing**: Never ignore `Result` values or hide failures behind broad fallbacks. Avoid `.unwrap()` / `.expect()` in non-test library code; return typed errors (`Result<T, E>`) or prove invariants structurally through the type system.
- **Dead Code & Speculative Generality**: Leave zero unused functions, unused parameters, commented-out code, unrequested `TODO`s, or one-off wrapper traits with a single concrete caller and no test/boundary need.
- **Mutable Aliasing & Hidden Side Effects**: Prefer pure functions and explicit state transitions over hidden mutations. Make side effects obvious from function names and signatures.
- **Unsafe Code**: Workspace crates set `unsafe_code = "forbid"`. `app` sets `unsafe_code = "deny"` solely for the minimal `wasm32` entropy import in `app/src/entropy.rs`; do not add new `#[allow(unsafe_code)]`.

## Comments & Naming

- Choose precise, domain-accurate names so code reads clearly without narration.
- Default to no comments. Add a brief comment (1-2 lines) only for a durable, non-obvious invariant, protocol/platform constraint, or external reference that the code cannot express.

## Testing Standards

- Write deterministic unit tests for every new domain rule, protocol frame, and bug fix.
- For bug fixes, add a focused regression test that reproduces the defect before applying the fix.
- Test observable behavior through public APIs using in-memory collaborators; avoid testing private implementation details.
- Use table-driven tests when validating the same rule across representative and boundary inputs.
- Never weaken tests, types, or lints to make a check pass.

## Quality Gates

Run the workspace checks before finishing any code change:

```bash
mise run rust
```

This runs:
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings` (enforcing `clippy.toml` and workspace lints)
- `cccc --top-cognitive 5 .` (enforcing `cccc.toml`: max cognitive 15, max cyclomatic 15)
- `cargo test --workspace`

When changing `app/`, `rise-render`'s `wasm32` code, or web packaging, also verify:

```bash
mise run web
```
