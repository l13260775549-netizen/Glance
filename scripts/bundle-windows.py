"""CLI compatibility entry point for glance_tools.release.archives."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.release.archives import bundle_windows
    else:
        from glance_tools.release.archives import bundle_windows
    bundle_windows()
