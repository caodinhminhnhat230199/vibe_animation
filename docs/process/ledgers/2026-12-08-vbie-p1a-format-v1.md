# SDD ledger — plan: docs/superpowers/plans/2026-12-08-vbie-p1a-format-v1.md

Spec: docs/superpowers/specs/2026-12-08-vbie-p1-design.md (P1a section); parent docs/superpowers/specs/2026-11-30-vbie-architecture-design.html
Branch: feat/p1-format-v1 (base e448258). User: local commits only, no remote/push; proceed without questions, present results at end.
Env: Rust via `export PATH=/opt/homebrew/opt/rustup/bin:$HOME/.cargo/bin:$PATH`; disk now 157 GiB free.

## Plan-author calls (treated as rulings; see plan commit e448258 report)
- Ruling: codegen at core/tools/codegen (crate vbie-codegen) — workspace members outside core/ awkward — cost: path differs from design text.
- Ruling: varuint = unsigned LEB128 of u32, ≤5 bytes, shortest encoding only — enables byte-identical round trip — cost: rejects some valid-but-long encodings from other writers.
- Ruling: header flags must be 0, major must be 1, minRuntime > 1.0 rejected; JSON minRuntime is {major,minor} object — cost: differs from parent spec's "1.0" string example.
- Ruling: JSON floats parsed raw → f32, written shortest f32; canonical JSON layout pinned — cost: stricter writer.
- Ruling: objects whose parent/required ref was skipped are dropped transitively; refs to never-existing ids are errors — cost: none expected.
- Ruling: unknown enum value = error — cost: future enum values need minRuntime bump.
- Ruling: debug rounding contract valid for |v| < 1e9 — cost: huge values diverge in debug text only.
- Ruling: P0 bounce copied to fixtures/legacy/bounce-0.1.vbie.json; fixtures/bounce.vbie.json becomes v1; flutter gallery asset stays P0 and is migrated at load — cost: gallery asset stale until P1c.

## Pre-flight
Plan authored by an opus subagent with the writing-plans self-review; tasks are a sequential chain (T1 registry/codegen → T2 binary → T3 JSON/from_bytes → T4 validation → T5 runtime switch → T6 rounding (independent of T2–T5) → T7 CLI/fixtures/ADR). Controller did not re-read every task body (context budget); per-task reviewers check brief vs shared contracts.

## Progress
- Task 1: dispatched (base e448258, implementer ae17ccbff785bab67, sonnet)
- Task 1: implementer DONE (6df97c9) → review
- Ruling: reviewer reports that give Spec ✅ and zero Critical/Important but omit the Assessment line are treated as Approved — re-asking costs a round trip and cannot change the outcome — cost: none.
- Task 1: complete (commits e448258..6df97c9, review clean)
- Task 1: minor (deferred): reserved range `as u16` truncation; registry.rs 463 lines (split); `Default` enum shadows prelude; no keyword/collision check for generated identifiers; owner error lacks property name; deny_unknown_fields only on Raw/RawProp; extra validation rules untested; AGENTS.md mentions vbie-cli early, core/AGENTS.md omits vbie-schema; llvm-cov with vbie-schema unmeasured
- Task 2: dispatched (base 6df97c9, sonnet)
- Task 2: implementer DONE (33c97c4) → review
- Task 2: complete (commits 6df97c9..33c97c4, review clean)
- Task 2: minor (deferred, MEDIUM): read_object with_capacity(n) up to ~12x input size on hostile file → cap pre-allocation (fix in final wave)
- Task 2: minor (deferred): truncated varuint reports BadVarint (plan-mandated); bool/bytes kinds untested; write_binary `as u32` counts; model.rs lacks docs; mangled test comment
- Task 3: dispatched (base 33c97c4, sonnet)
- Task 3: implementer DONE_WITH_CONCERNS (e22a748): no RED evidence (impl before tests); concerns observational → review
- Task 3: complete (commits 33c97c4..e22a748, review clean)
- Task 3: minor (deferred, MEDIUM): JSON duplicate detection gaps (null-then-value, duplicate "type", duplicate root keys) → final wave
- Task 3: minor (deferred): key read as String; write_json drops unknown keys silently (doc it); single-pass error precedence; garbage test lacks deep nesting; form feed treated as whitespace
- Task 4: dispatched (base e22a748, sonnet)
- Task 4: implementer DONE_WITH_CONCERNS (d980427): no RED; concerns observational → review
- Task 4: complete (commits e22a748..d980427, review clean)
- Task 4: minor (deferred, MEDIUM): check_types indexes objs[index[&target]] relying on invariant → use get(); skipped id colliding with a live id kills the live object's holders → final wave
- Task 4: minor (deferred): undecodable skipped ids can't seed orphan drop (document); no binary orphan-drop test; linear tests assert results not time; is_required keyed by property
- Task 5: dispatched (base d980427, sonnet)
- Task 5: implementer DONE_WITH_CONCERNS (a3bdaec): goldens unchanged, cov 96.94%, web 11, flutter 19; no RED → review
- Task 5: complete (commits d980427..a3bdaec, review clean; controller verified fixtures/golden unchanged since P0)
- Task 5: minor (deferred): stale vbie-format description/doc comments mention P0/.vbie.json only → carry into Task 7; from_json alias doc; ignored KeyedProperty no longer claims artboard (untested 2-artboard case); golden test body duplicated
- Task 6: dispatched (base a3bdaec, sonnet)
- Task 6: implementer DONE (f1752e6), RED in 3 langs, goldens unchanged → review
- Task 6: complete (commits a3bdaec..f1752e6, review clean)
- Task 6: minor → carried into Task 7: add vectors (00000001, 80000001, 4e6e6b27, 4e6e6b28, 3e400000, be400000, 3a03126f, f32 nearest 0.0004999) + trim() line parsing in TS/Dart tests
- Task 7: dispatched (base f1752e6, sonnet)
- Task 7: implementer DONE (75e206a), cov 96.38% → review
- Task 7: review Needs fixes (1 Important: ADR-0003 missing base64, P0 spellings/migration/source_version, JSON minRuntime optional default, #RRGGBB, unknown root fields ignored, writer emits 1.0 flags 0)
- Task 7: fix round 1/5 dispatched (resume a35f0bd5fd2e5afde; also Minor 1 CLI finite size/time)
- Task 7: fix round 1/5 (ADR addressed; dump-arg test missing → open; commits 75e206a..48f6ffe)
- Task 7: fix round 2/5 (1 addressed, 0 open; commits 48f6ffe..73788ce)
- Task 7: complete (commits f1752e6..73788ce, review clean after 2 rounds)
- Final review P1a: dispatched (opus) over e448258..73788ce
- Final review P1a: With fixes — 3 Important + 5 fix-before-P1b minors → one fix wave (final-fix-findings.md)
- Ruling: minRuntime is computed by writers from a per-entry registry `since` (types, properties, enum values) — makes old-runtime rejection mechanical instead of an authoring rule — cost: registry/codegen grows one optional field.
- P1a fix wave: DONE_WITH_CONCERNS (73788ce..4278260); RSS 222→19 MB bin, 155→19 MB json → scoped re-review
- P1a fix wave re-review: 8/8 addressed (commits 73788ce..4278260); RSS 21 MB on hostile 16 MiB files
- P1a: parked — JSON unknown-type object with a duplicate known key loses its id → children error instead of dropped (binary keeps it) — Ruling: carry into P1b plan Task 1 (keep first id even after has_dup) — cost: clean error on hostile input until then
- P1a: parked — `<Table>Since` generated names could clash with a future enum name; coarse minRuntime bump on widening (document) — Ruling: P1b plan adds codegen clash check + ADR sentence — cost: none now
- P1a: COMPLETE (e448258..4278260)
