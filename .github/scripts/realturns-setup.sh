#!/usr/bin/env bash
# Installs one agent at a fixed version and points it at the local Ollama of the job, with MODEL. No account and no
# key: where an agent insists on a key, it gets the word "ollama", which Ollama ignores. Settings for the agent go to
# GITHUB_ENV, programs to GITHUB_PATH.
set -euo pipefail

agent="$1"
api="http://127.0.0.1:11434"
v1="$api/v1"
bin="$HOME/.local/bin"
# As Windows writes it there: Savrion and the agents aren't in Git's bash.
native() { if [ "$RUNNER_OS" = Windows ]; then cygpath -w "$1"; else echo "$1"; fi; }
addpath() { native "$1" >> "$GITHUB_PATH"; export PATH="$1:$PATH"; }
mkdir -p "$bin"
addpath "$bin"
put() { echo "$1=$2" >> "$GITHUB_ENV"; }
npmi() { npm install --global --no-audit --no-fund "$@"; }
uvi() {
  if [ "$RUNNER_OS" = Windows ]; then
    powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://astral.sh/uv/$UV/install.ps1 | iex"
  else
    curl -LsSf "https://astral.sh/uv/$UV/install.sh" | sh
  fi
  "$bin/uv" tool install "$@"
}

# The same provider for OpenCode and Kilo, which is a fork of it.
opencode_config() {
  cat <<EOF
{ "\$schema": "$1",
  "model": "ollama/$MODEL",
  "provider": { "ollama": { "npm": "@ai-sdk/openai-compatible", "name": "Ollama",
    "options": { "baseURL": "$v1", "apiKey": "ollama" },
    "models": { "$MODEL": { "name": "$MODEL", "tool_call": true,
      "limit": { "context": 32768, "output": 4096 } } } } } }
EOF
}

case "$agent" in
  opencode)
    npmi "opencode-ai@$OPENCODE"
    mkdir -p "$HOME/.config/opencode"
    opencode_config https://opencode.ai/config.json > "$HOME/.config/opencode/opencode.json"
    ;;
  kilo)
    npmi "@kilocode/cli@$KILO"
    mkdir -p "$HOME/.config/kilo"
    opencode_config https://app.kilo.ai/config.json > "$HOME/.config/kilo/kilo.json"
    put KILO_TELEMETRY_LEVEL off
    put KILO_DISABLE_AUTOUPDATE 1
    ;;
  cline)
    npmi "cline@$CLINE"
    cline auth -p openai-compatible -k ollama -m "$MODEL" -b "$v1" </dev/null || echo "::warning::cline auth failed"
    put CLINE_PROVIDER openai-compatible
    put CLINE_API_KEY ollama
    put CLINE_MODEL "$MODEL"
    ;;
  qwen)
    npmi "@qwen-code/qwen-code@$QWEN"
    mkdir -p "$HOME/.qwen"
    cat > "$HOME/.qwen/settings.json" <<EOF
{ "security": { "auth": { "selectedType": "openai" } },
  "model": { "name": "$MODEL" },
  "modelProviders": { "openai": [ { "id": "$MODEL", "name": "$MODEL (Ollama)",
      "baseUrl": "$v1", "envKey": "OPENAI_API_KEY",
      "generationConfig": { "contextWindowSize": 32768 } } ] },
  "privacy": { "usageStatisticsEnabled": false } }
EOF
    put OPENAI_API_KEY ollama
    put OPENAI_BASE_URL "$v1"
    put OPENAI_MODEL "$MODEL"
    ;;
  goose)
    if [ "$RUNNER_OS" = Windows ]; then
      powershell -NoProfile -ExecutionPolicy Bypass -Command "\$env:GOOSE_VERSION='$GOOSE'; \$env:CONFIGURE='false'; Invoke-Expression (Invoke-RestMethod 'https://raw.githubusercontent.com/block/goose/$GOOSE/download_cli.ps1')"
      config="$APPDATA/Block/goose/config"
    else
      curl -fsSL "https://github.com/block/goose/releases/download/$GOOSE/download_cli.sh" -o "$RUNNER_TEMP/goose.sh"
      GOOSE_VERSION="$GOOSE" CONFIGURE=false bash "$RUNNER_TEMP/goose.sh" </dev/null
      config="$HOME/.config/goose"
    fi
    mkdir -p "$config"
    cat > "$config/config.yaml" <<EOF
GOOSE_PROVIDER: ollama
GOOSE_MODEL: $MODEL
OLLAMA_HOST: $api
GOOSE_DISABLE_KEYRING: true
GOOSE_TELEMETRY_ENABLED: false
extensions:
  developer: { type: builtin, name: developer, enabled: true, bundled: true, timeout: 300 }
EOF
    put GOOSE_PROVIDER ollama
    put GOOSE_MODEL "$MODEL"
    put GOOSE_DISABLE_KEYRING 1
    put OLLAMA_TIMEOUT 1200
    ;;
  vibe)
    uvi --python 3.12 "mistral-vibe==$VIBE"
    mkdir -p "$HOME/.vibe"
    cat > "$HOME/.vibe/config.toml" <<EOF
active_model = "qwen-local"
enable_telemetry = false
enable_update_checks = false
[[providers]]
name = "ollama"
api_base = "$v1"
api_key_env_var = ""
api_style = "openai"
backend = "generic"
[[models]]
name = "$MODEL"
provider = "ollama"
alias = "qwen-local"
max_context_length = 32768
EOF
    put VIBE_HOME "$(native "$HOME/.vibe")"
    ;;
  kimi)
    npmi "@moonshot-ai/kimi-code@$KIMI"
    mkdir -p "$HOME/.kimi-code"
    cat > "$HOME/.kimi-code/config.toml" <<EOF
default_model = "qwen-local"
telemetry = false
[providers.ollama]
type = "openai"
base_url = "$v1"
api_key = "ollama"
[models.qwen-local]
provider = "ollama"
model = "$MODEL"
max_context_size = 32768
capabilities = ["tool_use"]
EOF
    put KIMI_DISABLE_TELEMETRY 1
    ;;
  aider)
    uvi --python 3.12 "aider-chat==$AIDER"
    put OLLAMA_API_BASE "$api"
    put AIDER_MODEL "ollama_chat/$MODEL"
    put AIDER_ANALYTICS_DISABLE true
    put AIDER_SHOW_MODEL_WARNINGS false
    put AIDER_CHECK_MODEL_ACCEPTS_SETTINGS false
    put AIDER_EDIT_FORMAT whole
    put AIDER_MAP_TOKENS 1024
    ;;
  codex-acp|codex-acp-read-only)
    npmi "@openai/codex@$CODEX" "@agentclientprotocol/codex-acp@$CODEX_ACP"
    mkdir -p "$HOME/.codex"
    cat > "$HOME/.codex/config.toml" <<EOF
model = "$MODEL"
model_provider = "ollama"
oss_provider = "ollama"
model_context_window = 32768
check_for_update_on_startup = false
[analytics]
enabled = false
[feedback]
enabled = false
EOF
    put CODEX_OSS_BASE_URL "$v1"
    put NO_BROWSER 1
    ;;
  claude-acp)
    npmi "@anthropic-ai/claude-code@$CLAUDE" "@agentclientprotocol/claude-agent-acp@$CLAUDE_ACP"
    put ANTHROPIC_BASE_URL "$api"
    put ANTHROPIC_AUTH_TOKEN ollama
    for m in ANTHROPIC_MODEL ANTHROPIC_DEFAULT_OPUS_MODEL ANTHROPIC_DEFAULT_SONNET_MODEL ANTHROPIC_DEFAULT_HAIKU_MODEL CLAUDE_CODE_SUBAGENT_MODEL; do
      put "$m" "$MODEL"
    done
    put CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC 1
    put DISABLE_AUTOUPDATER 1
    put DISABLE_TELEMETRY 1
    put DISABLE_ERROR_REPORTING 1
    ;;
  copilot)
    npmi "@github/copilot@$COPILOT"
    put COPILOT_PROVIDER_BASE_URL "$v1"
    put COPILOT_MODEL "$MODEL"
    put COPILOT_OFFLINE true
    put COPILOT_PROVIDER_MAX_PROMPT_TOKENS 30000
    put COPILOT_PROVIDER_MAX_OUTPUT_TOKENS 4096
    ;;
  droid)
    npmi "droid@$DROID"
    mkdir -p "$HOME/.factory"
    cat > "$HOME/.factory/settings.json" <<EOF
{"customModels":[{"model":"$MODEL","displayName":"Local Qwen","id":"custom:local-qwen","baseUrl":"$v1","apiKey":"ollama","provider":"generic-chat-completion-api","maxOutputTokens":4096}]}
EOF
    ;;
  crow)
    uvi --python 3.13 "crow-cli==$CROW"
    mkdir -p "$HOME/.agents/crow"
    cat > "$HOME/.agents/crow/config.yaml" <<EOF
providers:
  ollama:
    base_url: $v1
    api_key: ollama
models:
  qwen:
    provider: ollama
    model: $MODEL
EOF
    ;;
  kimchi)
    curl -fsSL https://github.com/getkimchi/kimchi/releases/latest/download/install.sh -o "$RUNNER_TEMP/kimchi.sh"
    # It installs to /usr/local.
    sudo -E bash "$RUNNER_TEMP/kimchi.sh" </dev/null
    put KIMCHI_DISABLE_BUILTIN_PROVIDERS 1
    ;;
  grok)
    npmi "@xai-official/grok@$GROK"
    mkdir -p "$HOME/.grok"
    cat > "$HOME/.grok/config.toml" <<EOF
[model.ollama-qwen]
model = "$MODEL"
base_url = "$v1"
api_backend = "chat_completions"
[models]
default = "ollama-qwen"
EOF
    put GROK_MODELS_BASE_URL "$v1"
    put GROK_CODE_XAI_API_KEY ollama
    put XAI_API_KEY ollama
    ;;
  interpreter)
    curl -fsSL https://www.openinterpreter.com/install -o "$RUNNER_TEMP/oi.sh"
    OPEN_INTERPRETER_NONINTERACTIVE=1 OPEN_INTERPRETER_RELEASE="$INTERPRETER" sh "$RUNNER_TEMP/oi.sh" </dev/null
    addpath "$HOME/.openinterpreter/bin"
    mkdir -p "$HOME/.openinterpreter"
    cat > "$HOME/.openinterpreter/config.toml" <<EOF
model = "$MODEL"
model_provider = "ollama"
EOF
    put CODEX_OSS_BASE_URL "$v1"
    ;;
  stakpak)
    curl -sSL https://stakpak.dev/install.sh -o "$RUNNER_TEMP/stakpak.sh"
    bash "$RUNNER_TEMP/stakpak.sh" </dev/null
    mkdir -p "$HOME/.stakpak"
    cat > "$HOME/.stakpak/config.toml" <<EOF
[profiles.default]
provider = "local"
model = "ollama/$MODEL"
[profiles.default.providers.ollama]
type = "custom"
api_endpoint = "$v1"
[settings]
EOF
    ;;
  poolside)
    mkdir -p "$RUNNER_TEMP/pool"
    curl -fsSL "https://downloads.poolside.ai/pool/$POOL/pool-linux-amd64.tar.gz" | tar -xz -C "$RUNNER_TEMP/pool"
    find "$RUNNER_TEMP/pool" -type f | head -20
    cp "$(find "$RUNNER_TEMP/pool" -type f -name 'pool*' -perm -u+x | head -1)" "$bin/pool"
    put POOLSIDE_STANDALONE_BASE_URL "$v1"
    put POOLSIDE_API_KEY ollama
    put POOLSIDE_STANDALONE_MODEL "$MODEL"
    ;;
  minimax)
    npmi "@minimax-ai/code@$MINIMAX"
    MCODE_PROVIDER_API_KEY=ollama mcode provider add --name ollama --base-url "$v1" --api-format openai-completions \
      --model "$MODEL" --api-key-env MCODE_PROVIDER_API_KEY --use </dev/null || echo "::warning::mcode provider add failed"
    put MCODE_PROVIDER_API_KEY ollama
    ;;
  junie)
    curl -fsSL https://junie.jetbrains.com/install.sh -o "$RUNNER_TEMP/junie.sh"
    bash "$RUNNER_TEMP/junie.sh" </dev/null
    mkdir -p "$HOME/.junie/models"
    cat > "$HOME/.junie/models/local-ollama.json" <<EOF
{"baseUrl":"$v1/chat/completions","apiType":"OpenAICompletion","id":"$MODEL"}
EOF
    put JUNIE_MODEL custom:local-ollama
    ;;
  gemini)
    # Gemini CLI speaks only Google's API. LiteLLM turns that into calls to Ollama, for every model name it asks for.
    npmi "@google/gemini-cli@$GEMINI"
    uvi --python 3.12 "litellm[proxy]"
    cat > "$RUNNER_TEMP/litellm.yaml" <<YAML
model_list:
  - model_name: "*"
    litellm_params:
      model: ollama_chat/$MODEL
      api_base: $api
  - model_name: local
    litellm_params:
      model: ollama_chat/$MODEL
      api_base: $api
# Only on this runner, on 127.0.0.1, for this one job.
general_settings:
  dangerously_permit_weak_or_unset_master_key: true
YAML
    nohup "$bin/litellm" --config "$RUNNER_TEMP/litellm.yaml" --host 127.0.0.1 --port 4000 >"$RUNNER_TEMP/litellm.log" 2>&1 &
    disown || true
    for _ in $(seq 90); do curl -sf http://127.0.0.1:4000/health/liveliness && break; sleep 2; done
    echo
    curl -sf http://127.0.0.1:4000/health/liveliness || { tail -30 "$RUNNER_TEMP/litellm.log"; exit 1; }
    mkdir -p "$HOME/.gemini"
    cat > "$HOME/.gemini/settings.json" <<JSON
{ "security": { "auth": { "selectedType": "gemini-api-key" }, "folderTrust": { "enabled": false } },
  "model": { "name": "local" },
  "privacy": { "usageStatisticsEnabled": false },
  "general": { "disableAutoUpdate": true, "disableUpdateNag": true } }
JSON
    put GOOGLE_GEMINI_BASE_URL http://127.0.0.1:4000
    put GEMINI_API_KEY ollama
    put GEMINI_MODEL local
    ;;
  *)
    echo "::error::No setup for $agent"
    exit 1
    ;;
esac
hash -r
echo "Installed $agent"
