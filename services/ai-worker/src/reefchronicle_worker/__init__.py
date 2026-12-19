"""ReefChronicle local AI worker.

Runs on the diver's desktop only. Speaks NDJSON over stdin/stdout (docs/ai/worker-protocol.md)
and loads models through swappable adapters (docs/architecture/ai.md).
"""

from importlib.metadata import version

__version__ = version("reefchronicle-worker")
