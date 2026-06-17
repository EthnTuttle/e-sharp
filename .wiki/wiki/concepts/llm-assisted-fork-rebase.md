---
title: "LLM-Assisted Fork Rebase Workflow"
category: concept
sources:
  - raw/articles/2026-06-17-llm-assisted-code-porting-rebase.md
  - raw/articles/2026-06-17-cargo-patch-failure-modes-diagnostics.md
created: 2026-06-17
updated: 2026-06-17
tags: [llm, claude-code, rebase, fork-management, workflow, ai]
aliases: [AI rebase, LLM fork maintenance, claude-code rebase]
confidence: medium
volatility: warm
verified: 2026-06-17
summary: "A concrete workflow for using Claude Code to rebase forked dependencies onto restructured upstreams, covering the understand-spec-port-verify cycle with specific prompts and tool patterns."
---

# LLM-Assisted Fork Rebase Workflow

> When upstream restructures code (files merged, APIs renamed, modules reorganized), traditional rebase fails with cascading conflicts. LLM coding tools excel at this "squash and re-apply" scenario — understanding the semantic intent of patches and porting them to new structures.

## When LLM Tooling Helps Most

AI-assisted code migration works best for "upgrades that are not quite straightforward enough to be solved by a mass refactoring tool, but not a complete redesign" (ThoughtWorks). This maps directly to:

- Upstream merged 2 files into 1 → your patches to the old files need porting
- Upstream renamed APIs → your calls need updating semantically, not textually
- Upstream reorganized modules → your additions need new homes
- 5-20 patches need porting with context of what each does

It does NOT help much for:
- Clean rebases (git handles these fine)
- Complete rewrites where upstream is unrecognizable
- Trivial version bumps

## The Four-Phase Workflow

### Phase 1: Understand Upstream Changes

Use Claude Code plan mode + subagents:

```
1. Enter plan mode (read-only investigation)
2. Spawn subagent: "Compare v0.3.3 and v0.4.0 of sv2-apps.
   Map old file paths to new paths.
   Document all API renames.
   Identify structural changes (merges, splits, moves)."
3. Produce a mapping document:
   - old/path/file.rs → new/path/mod.rs
   - OldType::method() → NewType::new_method()
   - removed: status_sender, added: LoopControl
```

### Phase 2: Generate Per-Commit Specs

For each semantic unit to port, create a spec:

```markdown
# Port: JDC mint connection and share reporting

## Original intent
Connect JDC to ehash-mint for share reporting and token minting.

## Original locations
- miner-apps/jd-client/src/lib/mod.rs (lines 45-120)
- miner-apps/jd-client/src/lib/channel_manager.rs (lines 200-280)

## New locations (from Phase 1 mapping)
- miner-apps/jd-client/src/lib/mod.rs (unchanged path, restructured internals)
- miner-apps/jd-client/src/lib/channel_manager/mod.rs (absorbed from flat file)

## API changes to adapt
- remove_downstream → on_disconnect
- broadcast channel → HashMap<id, sender>
- ChannelManager → ChannelManagerIo (new IO wrapper)

## Constraints
- Must preserve waker delivery for fallback scenario
- MintConnectionSetup message type unchanged
- ShareReport serialization format unchanged
```

### Phase 3: Port Each Unit (Fan-Out)

```bash
# Sequential for dependent changes, parallel for independent ones
for spec in specs/*.md; do
  claude -p "Port the change described in $spec to the current codebase.
    The upstream is at v0.4.0. Adapt to new APIs and file structure.
    Run 'cargo build --workspace' to verify compilation.
    Return OK or FAIL with explanation." \
    --allowedTools "Read,Edit,Bash(cargo build*),Bash(cargo check*)"
done
```

For complex ports, use interactive sessions with worktree isolation:
```bash
claude --worktree  # isolated git worktree, safe to experiment
```

### Phase 4: Verify

After each ported unit:

```bash
# Automated checks
cargo tree -d --workspace                          # no duplicate crates
cargo tree -i <forked-crate> --workspace          # patch is active
cargo build --workspace --all-features            # compiles
cargo test --workspace                            # tests pass

# Fresh-context reviewer (separate session, not biased)
claude -p "Review the last 3 commits on this branch.
  Compare against the original patches in ehash-backup-20260603.
  Check for: dropped functionality, incorrect API usage,
  semantic shifts from the upstream restructuring.
  List any concerns." \
  --allowedTools "Read,Bash(git *)"
```

## LLM-Specific Advantages for Fork Rebasing

### 1. Semantic Understanding Over Textual Matching

LLMs understand that `remove_downstream(id)` and `on_disconnect(id)` serve the same purpose — a textual diff tool cannot make this connection.

### 2. Context Across File Boundaries

When upstream merges `channel.rs` + `sv1_server.rs` → `sv1_server/mod.rs`, the LLM can read all three files and understand where each piece of your patch belongs in the merged result.

### 3. API Adaptation

When upstream changes `fn new(config: Config) -> Self` to `fn new(config: Config, id: Id) -> Self`, the LLM identifies which call sites need the new parameter and what value to pass based on context.

### 4. Intent Preservation

The LLM can verify that a ported patch still achieves its original goal even when the implementation must change significantly due to upstream restructuring.

## Code Intelligence Augmentation

ThoughtWorks (April 2026) recommends augmenting LLMs with AST-aware tools:

- **LSP integration**: "find all references" and "rename this type everywhere" — fewer hallucinated edits, lower token consumption
- **OpenRewrite**: Lossless Semantic Trees for deterministic refactoring operations
- **JetBrains/Serena MCP servers**: Expose IDE refactoring capabilities to agents

Use deterministic tools for structural operations (rename all occurrences of a type); use LLMs for semantic operations (adapt this call site to the new API shape).

## Feedback Sensors Pattern

Wire automated checks into the agentic workflow so failures trigger self-correction:

```
Port attempt → cargo build → failure → LLM reads error → fixes → rebuild → success
```

This loop should operate during the coding session, not after. The LLM should be able to:
1. Attempt the port
2. Run `cargo check`
3. Read compiler errors
4. Fix them with understanding of intent
5. Iterate until clean

## Scaling: Batch Porting Across Multiple Forks

For the e-sharp case (3 forks needing rebase):

```bash
# CDK: trivial (branch switch, no porting needed)
cd forks/cdk && git checkout ehash-v0.16.x

# Stratum: simple (3 linear commits, likely auto-rebase)
cd forks/stratum && git rebase v1.9.0

# sv2-apps: LLM-assisted (15 commits, structural conflicts)
# → Full four-phase workflow above
```

Only sv2-apps needs the LLM workflow. The others are automatable.

## Anti-Patterns

- **Don't use LLMs for clean rebases** — git handles these trivially
- **Don't port blindly** — understand upstream changes first (Phase 1 is critical)
- **Don't skip verification** — the LLM may produce code that compiles but has subtle semantic drift
- **Don't use one massive session** — break into per-commit sessions to manage context
- **Don't trust without fresh-context review** — the porting session is biased toward its own output

## See Also

- [[fork-submodule-maintenance-patterns|Fork Maintenance Patterns]] — when to use which approach
- [[fork-sync-automation|Fork Sync Automation]] — automating the detection layer
- [[cargo-patch-failure-modes|Cargo Patch Failure Modes]] — what to verify post-rebase
- [[building-and-packaging-ehash|Building & Packaging]] — the build system these forks feed into

## Sources

- [LLM-Assisted Code Porting](../../raw/articles/2026-06-17-llm-assisted-code-porting-rebase.md)
- [Cargo Patch Failure Modes](../../raw/articles/2026-06-17-cargo-patch-failure-modes-diagnostics.md)
