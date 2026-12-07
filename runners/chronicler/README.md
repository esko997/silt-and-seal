# Silt & Seal Chronicler

Zero-dependency Python 3 daemon (`chronicler.py`) that watches the spectator API and posts a structured *Dying Earth / Dwarf Fortress* **Chronicle Dispatch** to `POST /v1/gm/chronicles` every `N` ticks (default `15`).

## Option A: Qwen Subscription API (recommended)

Keep credentials outside the repository (e.g. `~/.config/silt-and-seal/chronicler.env`, `chmod 600`):

```bash
export SILT_SERVER="http://127.0.0.1:7840"
export SILT_GM_TOKEN="<gm_token_from_tokens.json>"
export QWEN_API_BASE="https://dashscope-intl.aliyuncs.com/compatible-mode/v1"
export QWEN_API_KEY="sk-..."
export QWEN_MODEL="qwen-plus"
```

Then run:

```bash
source ~/.config/silt-and-seal/chronicler.env
python3 runners/chronicler/chronicler.py --every-ticks 15
```

## Option B: Local Chungus2 Ollama

```bash
SILT_GM_TOKEN="<gm_token>" \
  python3 runners/chronicler/chronicler.py \
  --api-base http://192.168.1.104:11434/v1 \
  --model qwen4:35b-a3b-unsloth \
  --every-ticks 15
```

## Quick One-Shot & Dry-Run

```bash
python3 runners/chronicler/chronicler.py --gm-token "$SILT_GM_TOKEN" --once --dry-run
```
