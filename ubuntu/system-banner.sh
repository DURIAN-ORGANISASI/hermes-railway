#!/bin/sh
[ -n "${UBUNTU_BANNER_SHOWN:-}" ] && return 0 2>/dev/null || true
export UBUNTU_BANNER_SHOWN=1
/usr/local/bin/hermes-railway banner
