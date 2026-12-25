"""Private, offline Windows setup for Redemption Gate."""

import time


def move_tree(source, destination):
    """Retry a private directory rename if Windows still has an open file handle."""
    for attempt in range(10):
        try:
            source.rename(destination)
            return
        except PermissionError as error:
            if getattr(error, "winerror", None) not in (5, 32, 33):
                raise
            if attempt == 9:
                raise PermissionError(
                    "Windows is using the prepared files. Close other copies of Gate and retry setup."
                ) from error
            time.sleep(min(.08 * 2**attempt, 1))
