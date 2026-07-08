---
title: "Bitcoin ASIC Miner Remote Configuration API Landscape"
source: synthesis (cgminer API-README, ESP-Miner http_server.c, braiins bos-plus-api proto, mujina-miner api/v0.rs)
type: article
tags: [miner-api, cgminer, axeos, braiins, whatsminer, vnish, mujina, remote-configuration, fleet-management]
ingested: 2026-07-07
confidence: high
summary: "Comprehensive comparison of remote configuration APIs for Bitcoin ASIC miners: CGMiner TCP/JSON socket (Antminer/Whatsminer), AxeOS REST (Bitaxe), Braiins OS+ gRPC, mujina HTTP/Axum, Whatsminer btminerRPC (AES-encrypted), and Vnish HTTPS REST. Covers protocol format, authentication, configurable parameters, and discovery methods."
---

# Bitcoin ASIC Miner Remote Configuration API Landscape

## Protocol Overview

Six major API families cover the Bitcoin ASIC miner configuration space:

| Firmware | Protocol | Port | Format | Auth | Discovery |
|----------|----------|------|--------|------|-----------|
| CGMiner (Antminer legacy) | TCP socket | 4028 | JSON | IP ACL | None (scan) |
| AxeOS / ESP-Miner (Bitaxe) | HTTP REST | 80 | JSON | None | mDNS `_http._tcp` |
| Mujina / Ember One | HTTP REST (Axum) | 7785 | JSON + OpenAPI | None | None (localhost) |
| Braiins OS+ | gRPC | 50051 | Protobuf | Token (JWT) | mDNS + CGMiner compat |
| Whatsminer (btminerRPC) | TCP socket | 4028 | JSON + AES-256-CBC | Password-derived AES key | UDP broadcast (14235) |
| Vnish | HTTPS REST | 443 | JSON | HTTP Digest | None (scan) |

## 1. CGMiner API (Port 4028)

The most widely deployed miner API. JSON-over-TCP socket protocol used by stock Antminer firmware (all S-series before S19) and as a compatibility layer in BFGMiner and Braiins OS.

### Request Format
```json
{"command":"pools","parameter":""}
```

### Key Configuration Commands (Privileged)

- **Pool management**: `addpool|URL,user,pass`, `removepool|N`, `switchpool|N`, `enablepool|N`, `disablepool|N`, `poolpriority|N,N,...`, `poolquota|N,quota`
- **ASIC tuning**: `ascset|N,opt,val` — device-specific settings (frequency, voltage)
- **System**: `save` (persist config), `restart`, `quit`, `hotplug`

### Authentication
- IP-based ACL: `--api-allow W:192.168.1.0/24,R:0.0.0.0/0`
- W = write access, R = read only, custom groups A-Z for fine-grained control
- No crypto auth — relies on network isolation

### Read Commands
`summary`, `pools`, `devs`, `devdetails`, `config`, `stats`, `notify`, `version`

## 2. AxeOS / ESP-Miner (Bitaxe)

Open-source REST API running on ESP32. Fully inspectable at github.com/skot/ESP-Miner.

### Endpoints

| Method | Path | Function |
|--------|------|----------|
| GET | `/api/system/info` | Device info, hostname, firmware |
| GET | `/api/system/asic` | ASIC chip settings |
| GET | `/api/system/statistics` | Hashrate, temps, voltages, fan |
| GET | `/api/system/scoreboard` | Block solution scoreboard |
| PATCH | `/api/system` | **Main config**: pool, freq, voltage, fan, hostname |
| POST | `/api/system/identify` | 30s LED blink |
| POST | `/api/system/restart` | Reboot |
| POST | `/api/system/pause` | Pause mining |
| POST | `/api/system/resume` | Resume mining |
| POST | `/api/system/OTA` | Firmware upload |
| GET | `/api/ws` | WebSocket log stream |
| GET | `/api/ws/live` | WebSocket live telemetry |

### Configurable via PATCH /api/system
- `stratumURL`, `stratumPort`, `stratumUser`, `stratumPassword`
- `frequency` (ASIC clock MHz)
- `coreVoltage` (millivolts)
- `fanspeed` (duty %), `autofanspeed` (bool)
- `hostname` (also changes mDNS name)

### Swarm Mode
AxeOS supports "Swarm mode" for multi-device orchestration via the same REST API applied across a fleet.

## 3. Mujina / Ember One (Rust/Axum)

Local codebase at `forks/mujina/mujina-miner/src/api/`. OpenAPI-documented at `/swagger-ui`.

### Current Endpoints

| Method | Path | Function |
|--------|------|----------|
| GET | `/api/v0/health` | Health check |
| GET | `/api/v0/miner` | Full telemetry snapshot |
| PATCH | `/api/v0/miner` | `{"paused": bool}` |
| GET | `/api/v0/boards` | List connected boards |
| GET | `/api/v0/boards/{name}` | Board by name |
| GET | `/api/v0/sources` | Job sources (pools) |
| GET | `/api/v0/sources/{name}` | Source by name |

### Telemetry Model
`MinerTelemetry`: uptime_secs, hashrate (H/s), shares_submitted, paused, boards[], sources[]
`BoardTelemetry`: name, model, serial, fans[], temperatures[], powers[], threads[]
`SourceTelemetry`: name, url, difficulty

### Planned but Not Wired
- `BoardCommand::SetFanTarget` — fan duty cycle per board (0-100% or auto)
- Pool configuration commands (not yet implemented)

### Access
- Binds to `127.0.0.1:7785` by default
- `MUJINA_API_LISTEN=0.0.0.0:7785` for network exposure
- No authentication (warns on non-localhost bind)

## 4. Braiins OS+ (gRPC/Protobuf)

Most comprehensive API. 15 .proto service definitions at github.com/braiins/bos-plus-api.

### Services

| Service | Key Operations |
|---------|---------------|
| ActionsService | Start, Stop, Restart, Reboot, PauseMining, ResumeMining, FactoryReset, LocateDevice |
| AuthenticationService | Login (returns token, 3600s TTL), SetPassword |
| ConfigurationService | GetMinerConfiguration, GetConstraints |
| MinerService | GetMinerStatus, GetMinerDetails, GetMinerStats, GetHashboards, GetErrors |
| PoolService | GetPoolGroups, CreatePoolGroup, UpdatePoolGroup, RemovePoolGroup |
| PerformanceService | SetPowerTarget, SetHashrateTarget, SetDPS, GetTunerState, SetPerformanceMode |
| CoolingService | GetCoolingState, SetCoolingMode (auto/manual/immersion/hydro) |
| NetworkService | Network configuration |
| UpgradeService | SystemUpgrade, RestoreStock |
| AdvancedSettingsService | GetSettings, SetSettings, GetSettingsSchema |

### Performance Tuning
- TunerMode: POWER_TARGET, HASHRATE_TARGET
- DPS (Dynamic Power Scaling): auto-shutdown boards to meet target
- Quick ramping for faster convergence

### Authentication
POST Login with username/password → JWT token → all subsequent calls include token header.

## 5. Whatsminer (btminerRPC)

MicroBT's proprietary protocol, based on CGMiner format but with AES encryption on M30S+ and newer.

### Encryption
- M30S+ and newer: AES-256-CBC encrypted payloads
- Key derived from admin password (salt + PBKDF2 or simple hash)
- Older models: plaintext JSON like CGMiner

### Key Commands
- Read: `summary`, `pools`, `devs`, `devdetails`, `get_miner_info`, `get_psu_info`
- Pool: `update_pools` (set 3 pool slots)
- Power: `set_power_mode` (normal/low), `adjust_power_target` (watts)
- Frequency: `set_target_freq`
- Fan: `set_fan_speed` (some firmware versions)
- System: `reboot`, `factory_reset`, `update_firmware`
- LED: `set_led` (locate device)

### Discovery
- Some models support `DeviceFind` UDP broadcast on port 14235
- Generally requires IP scanning on port 4028

## 6. Vnish Firmware

Third-party custom firmware for Antminer S19 series. No official public API documentation.

### Known Endpoints (from community integrations)
- `GET /api/v1/status` — hashrate, temperature, fans
- `GET /api/v1/info` — firmware version, model, serial
- `POST /api/v1/mining/pools` — pool configuration
- `POST /api/v1/mining/mode` — power profiles
- `POST /api/v1/mining/overclock` — per-chain frequency/voltage
- `POST /api/v1/cooling` — fan mode/target
- `POST /api/v1/system/reboot`
- `POST /api/v1/system/led`

### Authentication
HTTP Digest (username + password, same as web UI credentials).

## Configurable Parameters Comparison

| Parameter | CGMiner | AxeOS | Mujina | BOS+ | Whatsminer | Vnish |
|-----------|---------|-------|--------|------|------------|-------|
| Pool URL/user/pass | Yes | Yes | Read-only | Yes | Yes | Yes |
| ASIC frequency | ascset | PATCH | No (yet) | gRPC | Limited | Yes |
| Core voltage | ascset | PATCH | No (yet) | gRPC | No | Yes |
| Fan speed | No | PATCH | Planned | gRPC | Some FW | Yes |
| Power target (W) | No | No | No | gRPC | Yes | Yes |
| Pause/Resume | No | POST | PATCH | gRPC | No | No |
| Reboot | restart | POST | No (yet) | gRPC | Yes | Yes |
| LED identify | No | POST | No | gRPC | Yes | Yes |
| Firmware OTA | No | POST | No | gRPC | Yes | No |
| WebSocket telemetry | No | Yes | No | No | No | No |

## Sources
- CGMiner API-README: github.com/ckolivas/cgminer/blob/master/API-README
- ESP-Miner source: github.com/skot/ESP-Miner/blob/master/main/http_server/http_server.c
- Braiins OS+ gRPC: github.com/braiins/bos-plus-api/tree/main/proto/bos/v1
- Mujina local source: forks/mujina/mujina-miner/src/api/v0.rs
