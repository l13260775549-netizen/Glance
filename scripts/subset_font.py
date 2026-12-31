"""CLI compatibility entry point for glance_tools.release.fonts."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.release.fonts import main
    else:
        from glance_tools.release.fonts import main
    main()
