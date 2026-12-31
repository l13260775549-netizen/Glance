#!/usr/bin/env python3
"""CLI compatibility entry point for glance_tools.release.verify."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.release.verify import main
    else:
        from glance_tools.release.verify import main
    main()
