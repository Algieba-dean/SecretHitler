"""Shared internal validation helpers for the research package."""

from __future__ import annotations


def require_plain_int(
    value: object,
    name: str,
    *,
    min_value: int = 0,
    allow_none: bool = False,
) -> int | None:
    """Validate that ``value`` is a plain Python int (not bool/subclass) >= ``min_value``."""
    if value is None and allow_none:
        return None
    if type(value) is not int:
        raise ValueError(f"{name} must be a plain int, got {type(value).__name__}")
    if value < min_value:
        raise ValueError(f"{name} must be >= {min_value}, got {value}")
    return value
