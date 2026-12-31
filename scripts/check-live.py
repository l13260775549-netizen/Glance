"""CLI compatibility entry point for glance_tools.progress.live."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.progress.live import main
    else:
        from glance_tools.progress.live import main
    main()
