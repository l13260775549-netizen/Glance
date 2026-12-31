#!/usr/bin/env python3
"""CLI compatibility entry point for glance_tools.release.archives."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.release.archives import bundle_source
    else:
        from glance_tools.release.archives import bundle_source
    bundle_source()
