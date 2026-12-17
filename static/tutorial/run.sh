#!/bin/bash
set -e

cd "$(dirname "$0")"

VENV_DIR="venv"

if [ ! -d "$VENV_DIR" ]; then
    echo "Creating virtual environment..."
    python3 -m venv "$VENV_DIR"
fi

source "$VENV_DIR/bin/activate"

if [ -f "requirements.txt" ]; then
    pip install -q -r requirements.txt
else
    echo "requirements.txt not found!"
    exit 1
fi

MOCK_PID=""
cleanup() {
    if [ -n "$MOCK_PID" ]; then
        kill "$MOCK_PID" 2>/dev/null || true
    fi
}
trap cleanup EXIT INT TERM

echo "Starting mock HTTP backends (:8081 PULL, :8082 PUSH, :1112 sink)..."
python3 mock_backend.py &
MOCK_PID=$!

echo "Starting Jupyter Lab..."
jupyter lab
