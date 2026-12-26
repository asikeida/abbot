#!/usr/bin/env bash
# 启动器：./run.sh [--max N] [--backend adb|wda] ...
set -euo pipefail
cd "$(dirname "$0")"

export PYTHONUNBUFFERED=1  # 后台/重定向运行时日志实时可见

PY="./.venv/bin/python"
if [ ! -x "$PY" ]; then
  PY="python3"
fi
exec "$PY" main.py "$@"
