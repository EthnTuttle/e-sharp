# Integration Testing

## Test Environment

- ehash-dev regtest stack (bitcoind + ehash-jdc + ehash-mint + translator)
- Mock Bitaxe HTTP server (serves /api/system/info with test fixtures)
- Phone or emulator on same LAN

## Test Scenarios

1. **Discovery -> Configure -> Mine**
   - Start mock Bitaxe on port 80
   - App discovers via NSD
   - Configure with Translator address
   - Verify shares flow in Translator logs

2. **QR Pairing -> Dashboard**
   - Generate pairing QR from JDC
   - Scan in app
   - Verify dashboard shows mining status

3. **Token Lifecycle**
   - Mine shares until token issuance
   - Verify tokens appear in wallet
   - Melt to BOLT11 invoice on regtest LN
   - Verify payment preimage

4. **Error Recovery**
   - Kill Bitaxe mock -> verify "unreachable" state
   - Kill daemon -> verify reconnect with backoff
   - Disable WiFi -> verify offline banner + cached balance

## Mock Bitaxe Server

A simple HTTP server at `scripts/mock-bitaxe.py` serving:
- GET /api/system/info -> fixture JSON
- PATCH /api/system -> 200 OK
- POST /api/system/restart -> 200 OK

## Running

```bash
# Start regtest stack
just dev-up

# Start mock Bitaxe
python scripts/mock-bitaxe.py --port 80

# Install app on device
cd mobile/android && ./gradlew installDebug

# Run manual test scenarios above
```
