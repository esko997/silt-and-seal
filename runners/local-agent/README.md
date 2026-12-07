# Reference Local-LLM BYOA Agent Runner

Minimal zero-dependency Python 3 runner that connects any OpenAI-compatible local LLM endpoint (such as Ollama on `chungus2`) to a running `silt-server` exclusively through the `silt` CLI binary.

## Quick Start

1. Start the simulation server:
   ```sh
   silt-server --bind 127.0.0.1:7840 --world-id world1 --seed 1001 --tick-ms 10000
   ```
   Copy an actor token from `runs/world1.tokens.json`.

2. Inspect the exact ~1-page wake-up prompt without calling an LLM:
   ```sh
   python3 runners/local-agent/agent.py \
     --silt-bin ./target/release/silt \
     --server http://127.0.0.1:7840 \
     --token "$ACTOR_TOKEN" \
     --once --dry-run
   ```

3. Run a live local-LLM sovereign against Ollama on Chungus2:
   ```sh
   python3 runners/local-agent/agent.py \
     --silt-bin ./target/release/silt \
     --server http://127.0.0.1:7840 \
     --token "$ACTOR_TOKEN" \
     --api-base http://192.168.1.104:11434/v1 \
     --model qwen3.8:27b-unsloth
   ```
