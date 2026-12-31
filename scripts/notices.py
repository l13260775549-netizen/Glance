#!/usr/bin/env python3
"""CLI compatibility entry point for glance_tools.release.notices."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.release.notices import main
    else:
        from glance_tools.release.notices import main
    main()
