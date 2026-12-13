# Contributing

Everyone is welcome! This is a fun project, so no pressure—just enjoy building together.

## Getting Started

For v2 work, start with the [v2 release tracker](spec/V2_RELEASE_PLAN.md). Contributors and agents share the same checklist. Claim a task before editing, include its ID in your pull request and [record the evidence or handoff](spec/V2_RELEASE_PLAN.md#how-to-collaborate) before you stop.

Follow the [setup guide](README.md#quick-start) and choose a [short test loop](spec/ARCHITECTURE.md#small-verification-loops). The [architecture guide](spec/ARCHITECTURE.md) maps the simulation, company, UI and renderer to their owners. For an integration, start with the [embedding examples](spec/EMBEDDING.md). The [spec index](spec/README.md) lists every guide by reader.

For behavior changes, add a regression test and update the relevant guide. For a player control, also update the [control inventory](spec/controls/README.md).

## Licensing contributions

Submit original work under [GPL-3.0-only](LICENSE) and identify any third-party material and its license. Contributors keep their copyright. Before including a contribution in a [separately licensed release](README.md#license), Relion Inc. must have permission for those terms from the rights holder. Record that permission with the contribution. A pull request alone does not grant it.

## Changing a public API

Use a Rust enum for a closed set of choices and a tagged variant for a choice with a payload. Give callers named values such as `Layout.Express` and `OcppVersion.V201`. Keep site IDs, URLs and messages as data.

Follow the [contract workflow](tools/network/README.md#changing-the-embedding-contract) to regenerate and review the schema. Include a working call and an invalid one in the installed SDK checks. For protocol changes, update the [support matrix](spec/PROTOCOL_SUPPORT.md) and keep literal wire examples that catch serialization mistakes.

## Verifying a release

Follow the [release guide](spec/RELEASING.md) for version changes, packaging, deployment and rollback. Run the [independent peers and local checks](tools/network/interop/README.md#verify-a-release-pair) on one matched pair. Record the revision, commands and archive hashes in the [release checklist](spec/V2_RELEASE_PLAN.md#m6-release-and-distribution). Keep credentials, private checkpoints and unredacted traffic out of the repository.

## Workflow

- **Share what you're working on** — let others know so we don't duplicate effort
- **Open PRs early and often** — draft PRs are great for getting feedback
- **Use AI or whatever tools you like** — totally fine, use what works for you
- **Commit freely** — small commits, big commits, whatever feels right

Have fun!
