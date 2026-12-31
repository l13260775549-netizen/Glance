"""CLI compatibility entry point for glance_tools.progress.load."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.progress.load import main
    else:
        from glance_tools.progress.load import main
    main()
