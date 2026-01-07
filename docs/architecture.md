# Architecture

High-level architecture documentation for e#.

## Overview

```
┌─────────────────────────────────────────────────────────────┐
│                      ehash-cli                               │
├─────────────────────────────────────────────────────────────┤
│                      ehash-core                              │
├──────────────┬──────────────┬──────────────┬────────────────┤
│  ehash-pool  │  ehash-jdc   │ehash-translator│  ehash-dev   │
├──────────────┴──────────────┴──────────────┴────────────────┤
│                      ehash-utils                             │
├─────────────────────────────────────────────────────────────┤
│    PioneerHash/stratum    │    PioneerHash/cdk              │
└─────────────────────────────────────────────────────────────┘
```

## Components

- **ehash-core**: Core integration logic between Stratum V2 and CDK
- **ehash-pool**: Ecash-enabled mining pool
- **ehash-jdc**: Job Declarator Client with ecash mint/proxy
- **ehash-translator**: Sv1 to Sv2 translation proxy
- **ehash-cli**: Command-line interface
- **ehash-dev**: Local development environment
- **ehash-utils**: Shared utilities
