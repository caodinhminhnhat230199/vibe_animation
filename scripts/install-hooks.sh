#!/usr/bin/env bash
# Points git at the repo's hooks (scripts/hooks). Run once per clone.
set -euo pipefail
cd "$(dirname "$0")/.."
git config core.hooksPath scripts/hooks
chmod +x scripts/hooks/*
echo "hooks installed: core.hooksPath=scripts/hooks"
