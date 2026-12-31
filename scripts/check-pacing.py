"""CLI compatibility entry point for glance_tools.progress.pacing."""
if __name__ == "__main__":
    if __package__:
        from .glance_tools.progress.pacing import main
    else:
        from glance_tools.progress.pacing import main
    main()
