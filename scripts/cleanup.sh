#!/usr/bin/env bash
# Cleanup script to kill orphaned ehash-dev processes
#
# Usage:
#   ./scripts/cleanup.sh           # Graceful shutdown (SIGTERM, wait, then SIGKILL)
#   ./scripts/cleanup.sh --force   # Immediate SIGKILL
#   ./scripts/cleanup.sh --data    # Also remove .ehash-dev symlink and temp directories

set -e

FORCE=false
CLEAN_DATA=false

for arg in "$@"; do
    case $arg in
        --force|-f)
            FORCE=true
            ;;
        --data|-d)
            CLEAN_DATA=true
            ;;
    esac
done

echo "Cleaning up ehash-dev processes..."

# List of process patterns to kill
# Note: bitcoin-node doesn't have "ehash-dev" in its args (only -datadir=/tmp/...)
# so we match by the unique temp directory pattern instead
PATTERNS=(
    "bitcoin-node.*ehash-dev-"
    "bitcoind.*ehash-dev"
    "sv2-tp"
    "pool_sv2"
    "jd_server"
    "ehash-jdc"
    "ehash-translator"
    "ehash-mint"
    "mujina-minerd"
    "ehash-dev up"
    "nix develop.*ehash-dev"
)

killed=0

for pattern in "${PATTERNS[@]}"; do
    pids=$(pgrep -f "$pattern" 2>/dev/null || true)
    
    if [ -n "$pids" ]; then
        for pid in $pids; do
            # Skip if it's this script's process
            if [ "$pid" = "$$" ]; then
                continue
            fi
            
            # Get process info for logging
            cmd=$(ps -p "$pid" -o comm= 2>/dev/null || echo "unknown")
            
            if [ "$FORCE" = true ]; then
                echo "  SIGKILL PID $pid ($cmd)"
                kill -KILL "$pid" 2>/dev/null || true
            else
                echo "  SIGTERM PID $pid ($cmd)"
                kill -TERM "$pid" 2>/dev/null || true
            fi
            killed=$((killed + 1))
        done
    fi
done

# Wait for graceful shutdown if not forcing
if [ $killed -gt 0 ] && [ "$FORCE" = false ]; then
    echo "Waiting for graceful shutdown (3s)..."
    sleep 3
    
    # Check if any are still running and SIGKILL them
    still_running=0
    for pattern in "${PATTERNS[@]}"; do
        pids=$(pgrep -f "$pattern" 2>/dev/null || true)
        if [ -n "$pids" ]; then
            for pid in $pids; do
                if [ "$pid" = "$$" ]; then
                    continue
                fi
                cmd=$(ps -p "$pid" -o comm= 2>/dev/null || echo "unknown")
                echo "  SIGKILL PID $pid ($cmd) - didn't respond to SIGTERM"
                kill -KILL "$pid" 2>/dev/null || true
                still_running=$((still_running + 1))
            done
        fi
    done
    
    if [ $still_running -gt 0 ]; then
        sleep 1
    fi
fi

if [ $killed -eq 0 ]; then
    echo "No processes found to kill"
fi

# Note: Lock file cleanup is no longer needed since each run uses a unique temp directory.
# The .ehash-dev symlink just points to the temp directory of the last run.

# Also kill any processes on ports in our typical range (10000-10050)
echo "Checking for processes on allocated ports..."
for port in $(seq 10000 10050); do
    pid=$(lsof -ti :$port 2>/dev/null || true)
    if [ -n "$pid" ]; then
        cmd=$(ps -p "$pid" -o comm= 2>/dev/null || echo "unknown")
        if [ "$FORCE" = true ]; then
            echo "  SIGKILL PID $pid ($cmd) on port $port"
            kill -KILL "$pid" 2>/dev/null || true
        else
            echo "  SIGTERM PID $pid ($cmd) on port $port"
            kill -TERM "$pid" 2>/dev/null || true
        fi
    fi
done

# Clean up data directory if requested
if [ "$CLEAN_DATA" = true ]; then
    # Remove the symlink
    if [ -L .ehash-dev ]; then
        # Follow symlink and clean up the temp directory it points to
        real_path=$(readlink -f .ehash-dev 2>/dev/null || true)
        echo "Removing .ehash-dev symlink..."
        rm -f .ehash-dev
        if [ -n "$real_path" ] && [ -d "$real_path" ]; then
            echo "Removing temp directory: $real_path"
            rm -rf "$real_path"
        fi
    elif [ -d .ehash-dev ]; then
        # Handle legacy fixed directory case
        echo "Removing .ehash-dev directory..."
        rm -rf .ehash-dev
    fi
    
    # Also clean up any orphaned temp directories from previous runs
    echo "Cleaning up orphaned temp directories..."
    rm -rf /tmp/ehash-dev-* 2>/dev/null || true
    echo "Done"
fi

echo "Cleanup complete!"
