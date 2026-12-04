#!/usr/bin/env bash
set -euo pipefail

llm_dir="$1"
output="$2"
head_perf="$3"
main_perf="${4:-}"
rounds="${PERF_ROUNDS:-5}"
port="${PERF_LLM_PORT:-8089}"
python="${PYTHON:-python3}"
source "$llm_dir/env.sh"

export OLLAMA_HOST="127.0.0.1:$port"
# Ollama refuses a relative models folder on Windows, and its own path style there is
# D:/a/..., which Git Bash only prints with pwd -W.
mkdir -p "$llm_dir/models"
export OLLAMA_MODELS="$(cd "$llm_dir/models" && { pwd -W 2>/dev/null || pwd; })"
export OLLAMA_NUM_PARALLEL=1
export OLLAMA_MAX_LOADED_MODELS=1
export OLLAMA_KEEP_ALIVE=-1
export OLLAMA_CONTEXT_LENGTH=4096
export OLLAMA_NO_CLOUD=1
url="http://127.0.0.1:$port"

"$PERF_OLLAMA" serve > "$llm_dir/server.log" 2>&1 &
server=$!
stop() {
  # Under Git Bash, kill does not reach the runner processes Ollama starts.
  if [ -r "/proc/$server/winpid" ]; then
    taskkill //F //T //PID "$(cat "/proc/$server/winpid")" > /dev/null 2>&1 || true
  fi
  kill "$server" 2>/dev/null || true
}
trap stop EXIT

ready=false
for _ in $(seq 1 300); do
  if curl -sf "$url/api/version" > /dev/null; then
    ready=true
    break
  fi
  if ! kill -0 "$server" 2>/dev/null; then
    cat "$llm_dir/server.log" >&2
    echo "The language model server stopped before it was ready" >&2
    exit 1
  fi
  sleep 1
done

if [ "$ready" != true ]; then
  cat "$llm_dir/server.log" >&2
  echo "The language model server was not ready after 5 minutes" >&2
  exit 1
fi

pulled=false
for attempt in 1 2 3; do
  if curl -sSf "$url/api/pull" -d "{\"model\": \"$PERF_LLM_MODEL\", \"stream\": false}" > /dev/null; then
    pulled=true
    break
  fi
  echo "Pulling $PERF_LLM_MODEL failed; trying again" >&2
  sleep $((10 * attempt))
done
if [ "$pulled" != true ]; then
  echo "Could not pull $PERF_LLM_MODEL after 3 attempts" >&2
  exit 1
fi
PERF_LLM_DIGEST="$("$python" "$(dirname "$0")/fetch-ollama.py" digest "$llm_dir")"
export PERF_LLM_DIGEST
# Run the model on the CPU, as the gate always did. Ollama has no server-wide switch, so
# re-create the tag with no layers on the GPU: same name, same weights, one extra setting.
# A runner whose virtual GPU is slower than its CPU would otherwise make the numbers jump.
if ! curl -sSf "$url/api/create" \
  -d "{\"model\": \"$PERF_LLM_MODEL\", \"from\": \"$PERF_LLM_MODEL\", \"parameters\": {\"num_gpu\": 0}, \"stream\": false}" > /dev/null; then
  echo "Could not pin $PERF_LLM_MODEL to the CPU" >&2
  exit 1
fi
echo "Measuring $PERF_LLM_MODEL ($PERF_LLM_DIGEST)" >&2

scenarios="$(dirname "$0")/scenarios.json"
rm -rf "$output"

measure() {
  local folder="$1" label="$2" first="$3" second="$4"
  mkdir -p "$folder/head"
  if [ -n "$main_perf" ]; then
    mkdir -p "$folder/main"
  fi
  for round in $(seq 1 "$rounds"); do
    if [ -z "$main_perf" ]; then
      order=(head)
    elif [ $((round % 2)) -eq 1 ]; then
      order=("$first" "$second")
    else
      order=("$second" "$first")
    fi
    for side in "${order[@]}"; do
      echo "${label}round $round of $rounds: $side" >&2
      if [ "$side" = head ]; then
        PERF_LLM_URL="$url" "$head_perf" "$scenarios" "$folder/head/$round.json"
      elif ! PERF_LLM_URL="$url" "$main_perf" "$scenarios" "$folder/main/$round.json"; then
        echo "::warning::The build of main could not be measured, so this run is not compared with main"
        rm -rf "$output/main" "$output/confirm"
        main_perf=""
        if [ "$folder" != "$output" ]; then
          return 0
        fi
      fi
    done
  done
}

echo "Warming up" >&2
PERF_LLM_URL="$url" "$head_perf" "$scenarios" "$llm_dir/warmup.json" > /dev/null
measure "$output" "" main head
if [ -n "$main_perf" ]; then
  verdict=0
  "$python" "$(dirname "$0")/perf_report.py" --needs-confirmation "$output" || verdict=$?
  if [ "$verdict" -eq 0 ]; then
    echo "A difference beyond the noise margin: measuring $rounds more rounds to confirm it" >&2
    measure "$output/confirm" "Confirming, " head main
  elif [ "$verdict" -ne 3 ]; then
    echo "Could not tell whether the rounds need confirming" >&2
    exit "$verdict"
  fi
fi
