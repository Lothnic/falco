"""Giving memory back to the system.

glibc keeps what a program frees, for the program's own next use. After a
speech model that is hundreds of MB held for nothing until the next dictation.
"""
import ctypes
import gc


def give_back():
    """Hand freed memory back to the system. Takes some milliseconds, so it is
    for a quiet moment, not for while someone dictates."""
    gc.collect()
    try:
        ctypes.CDLL(None).malloc_trim(0)
    except (AttributeError, OSError):
        pass                            # not glibc
