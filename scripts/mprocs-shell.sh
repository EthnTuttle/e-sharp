#!/usr/bin/env bash
# Shell initialization for mprocs user pane
# This provides a convenient environment for interacting with ehash-dev

# Set up environment variables for ehash-dev
export EHASH_DATA_DIR="${PWD}/.ehash-dev"
export EHASH_LOGS_DIR="${EHASH_DATA_DIR}/logs"
export EHASH_CONFIG_DIR="${EHASH_DATA_DIR}/config"

# Bitcoin CLI helper - pre-configured for regtest
alias btc="bitcoin-cli -regtest -datadir=${EHASH_DATA_DIR}/bitcoind -rpcport=18443 -rpcuser=ehashdev -rpcpassword=ehashdev"

# Useful aliases
alias fund="ehash-dev fund"
alias fund10="ehash-dev fund --blocks 10"
alias fund100="ehash-dev fund --blocks 100"
alias logs="ls -la ${EHASH_LOGS_DIR}"

# Show help on startup
echo ""
echo "============================================================"
echo "              ehash Development Shell"
echo "============================================================"
echo ""
echo "Available commands:"
echo "  fund          - Generate blocks (default: 10)"
echo "  fund10        - Generate 10 blocks"
echo "  fund100       - Generate 100 blocks"
echo "  btc <cmd>     - Run bitcoin-cli commands"
echo "  logs          - List log files"
echo ""
echo "Environment:"
echo "  EHASH_DATA_DIR:   ${EHASH_DATA_DIR}"
echo "  EHASH_LOGS_DIR:   ${EHASH_LOGS_DIR}"
echo ""
echo "Ports:"
echo "  Bitcoin RPC:       127.0.0.1:18443"
echo "  Template Provider: 127.0.0.1:8442"
echo "  Pool:              127.0.0.1:34255"
echo "  JDS:               127.0.0.1:34264"
echo "  ehash-jdc:         127.0.0.1:34265"
echo "  ehash-translator:  127.0.0.1:3333 (SV1 for miners)"
echo ""
