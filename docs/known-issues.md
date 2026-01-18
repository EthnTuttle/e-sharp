# Known Issues

## Mujina: "difficulty not a number" warning

**Status**: External issue (mujina bug)  
**Severity**: Low  
**Impact**: Mining works, but difficulty updates from pool are ignored

### Description

When using mujina-minerd with ehash-translator, you may see warnings like:

```
WARN stratum_v1::client: Error handling notification
    error=Invalid message format: difficulty not a number
```

### Root Cause

Mujina's Stratum V1 client uses `as_u64()` to parse the difficulty value in `mining.set_difficulty` notifications, but the Stratum V1 spec allows floating-point difficulty values. The ehash-translator (via stratum-translation crate) sends difficulty as `f64`.

**Location**: `mujina-miner/src/stratum_v1/client.rs:540`
```rust
let difficulty = arr[0]
    .as_u64()  // Should be as_f64() with conversion
    .ok_or_else(|| StratumError::InvalidMessage("difficulty not a number".to_string()))?;
```

### Workaround

None needed - mining continues to work because:
1. The error is caught and logged as a warning (non-fatal)
2. Mujina uses its default/initial difficulty for share validation
3. Shares are accepted by the pool

### Proper Fix

Fix in mujina to use `as_f64()` and convert to appropriate integer representation:
```rust
let difficulty = arr[0]
    .as_f64()
    .or_else(|| arr[0].as_u64().map(|v| v as f64))
    .ok_or_else(|| StratumError::InvalidMessage("difficulty not a number".to_string()))?;
```

### References

- Stratum V1 spec: difficulty can be integer or float
- Error appears on first share and after each new job
