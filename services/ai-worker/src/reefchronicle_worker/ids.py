"""UUIDv7 generation (time-ordered, globally unique; the project-wide ID scheme)."""

from __future__ import annotations

import os
import time
import uuid

_last_ms = 0
_counter = 0


def uuid7() -> str:
    """RFC 9562 UUIDv7 string. Monotonic within this process."""
    global _last_ms, _counter
    ms = time.time_ns() // 1_000_000
    if ms <= _last_ms:
        ms = _last_ms
        _counter += 1
    else:
        _last_ms = ms
        _counter = int.from_bytes(os.urandom(2), "big") & 0x0FFF
    if _counter > 0x0FFF:
        _last_ms = ms = ms + 1
        _counter = 0
    rand = int.from_bytes(os.urandom(8), "big") & 0x3FFF_FFFF_FFFF_FFFF
    value = (ms & 0xFFFF_FFFF_FFFF) << 80
    value |= 0x7 << 76
    value |= (_counter & 0x0FFF) << 64
    value |= 0b10 << 62
    value |= rand
    return str(uuid.UUID(int=value))
