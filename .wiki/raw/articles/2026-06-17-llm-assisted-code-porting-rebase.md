---
title: "LLM-Assisted Code Porting and Rebase Workflows"
source: https://www.nearform.com/digital-community/soloper-compressing-the-development-phase-of-a-mobile-to-web-port-with-github-copilot
type: article
tags: [llm, ai, rebase, code-porting, claude-code, migration]
created: 2026-06-17
summary: "Practical patterns for using LLM coding tools (Claude Code, Copilot) to assist with rebasing forked code onto restructured upstreams, including spec-driven porting, fan-out patterns, and verification workflows."
confidence: medium
---

# LLM-Assisted Code Porting and Rebase Workflows

## The Sweet Spot

AI-assisted code migration works best for "upgrades that are not quite straightforward enough to be solved by a mass refactoring tool, but not a complete redesign" (Martin Fowler/ThoughtWorks). This precisely describes the scenario of porting custom patches onto a structurally-refactored upstream.

## Pattern 1: Spec-Driven Porting (NearForm/Soloper)

A single developer ported a complex React Native app to React web in 7 weeks using Copilot. Key workflow:

- **The existing code IS your spec**: In brownfield scenarios (porting existing code), the AI has a concrete reference implementation to work from
- **Per-feature .prompt.md files**: ~40 individual spec files, each containing context about the migration goal, links to existing implementations, and agent-generated plans before implementation
- **Two-model strategy**: Planning (Opus for comprehensive plans) vs implementation (Sonnet for fast execution)
- **Human review mandatory**: AI outputs contained unnecessary complexity, redundant abstractions, overcomplicated hierarchies

### Workflow

1. Generate plan for each feature/commit
2. Review and refine plan
3. Implement with AI assistance
4. Review generated code
5. Optimize and commit

## Pattern 2: Multi-Agent Migration (ThoughtWorks/AutoGen)

Architecture: Two agents (engineer + developer) with tool functions: `see_file`, `modify_code`, `run_tests`.

A successful migration took 10 iterations: prompt → request files → modify code → run tests → interpret errors → fix → rerun tests → terminate.

### Challenges

- Requests grow exponentially (full context history each iteration)
- Syntax errors in generated code halt progress
- Success rates inconsistent (worked once, failed on similar files)
- Simple textual diffs problematic; IDE-integrated refactoring better

## Pattern 3: Claude Code Rebase Workflow

### Phase 1: Understanding (Plan Mode + Subagents)

```
# Enter plan mode for read-only investigation
# Use subagents to investigate upstream structure changes
# Map old paths → new paths
# Document API renames
# Identify where each custom commit lands in new structure
```

### Phase 2: Fan-Out Implementation

```bash
# Per-commit porting with focused prompts
for file in $(cat files.txt); do
  claude -p "Migrate $file from old API to new API. Return OK or FAIL." \
    --allowedTools "Edit,Bash(git commit *)"
done
```

### Phase 3: Verification

- Run test suite after each ported commit
- Use fresh-context subagent reviewer (won't be biased toward code it just wrote)
- Compare behavior pre/post rebase
- Writer/Reviewer pattern: Session A implements, Session B reviews

### Phase 4: Context Management

- `/clear` between unrelated commits
- Delegate exploration to subagents
- Each commit port as separate session for context clarity
- Worktree isolation for parallel experimental approaches

## Pattern 4: Code Intelligence as Agentic Tooling

ThoughtWorks Technology Radar (April 2026, Assess phase):

- LLMs process code as token streams without native understanding of call graphs, type hierarchies, or symbol connections
- Providing agents with AST-aware tools (LSP) enables "find all references" and "rename this type everywhere"
- Key benefit: "fewer hallucinated edits and significantly lower token consumption"
- Related tools: OpenRewrite (Lossless Semantic Trees), JetBrains MCP servers, Serena MCP server

## Pattern 5: Feedback Sensors for Coding Agents

ThoughtWorks Technology Radar (April 2026, Trial phase):

- Wire compilers, linters, tests into agentic workflows so "failures trigger timely self-correction"
- Implementation: reviewer agent model OR parallel companion process
- Sensors operate during coding and must report satisfactory results before commits
- Acts as "feedback backpressure, increasing trust in generated results"

## Recommended Workflow for Fork Rebases

1. **Understand upstream changes** (plan mode + subagents): Map old→new paths, document renames
2. **Generate per-commit specs** (.prompt.md per semantic unit): Original intent + old code + new API surface
3. **Port each unit** (fan-out): `claude -p` with focused prompts, worktree isolation
4. **Verify each port** (feedback sensors): Test suite, build, cargo tree -d, fresh-context reviewer
5. **Final review** (Writer/Reviewer): Separate session checks for dropped functionality, incorrect API usage, semantic shifts
